//! Topic graphs and per-edge operations.
use super::library::{WireError, json_server};
use domain::{
    dto::{
        ConnectionDetail, GraphEdge, GraphEdgeIdentity, GraphView, PaperRef, SharedReferencePage,
    },
    enums::ConnectionKind,
    error::AppError,
    evidence_graph::EvidenceGraph,
    ids::{ConnectionId, PaperId, TopicId},
};
use leptos::{prelude::server, server_fn::codec::Json};
use serde::{Deserialize, Serialize};
#[cfg(feature = "ssr")]
use {
    super::library::state,
    domain::{enums::ConnectionOverrideAction, values::ConnectionLabel},
    store::{
        authors::{AuthorRepo, normalize_name},
        connections::ConnectionRepo,
    },
};

/// Inclusive year bounds apply only to dated papers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphFilter {
    pub kinds: Option<Vec<ConnectionKind>>,
    pub year_range: Option<(i32, i32)>,
    pub author: Option<String>,
}

json_server! {
    /// Return source-linked evidence and comparable measurements from this topic.
    fn get_evidence_graph(topic_id:TopicId, query:Option<String>)->EvidenceGraph;
    "get_evidence_graph" {
        use domain::search::{SearchFilter, SearchMode};
        use search::{hybrid::RetrievalConfig, service::SearchService};
        let app=state()?;
        let query=query.as_deref().map(str::trim).filter(|text| !text.is_empty());
        let ranked = if let Some(query)=query {
            let configuration=RetrievalConfig::from(app.settings.as_ref());
            let matches=SearchService::new(app.db.clone(),configuration,None)
                .search(topic_id,query,SearchMode::Keyword,&SearchFilter::default(),50).await?;
            Some(matches.hits.into_iter().map(|hit| (hit.passage_id,hit.snippet)).collect())
        } else {
            store::topics::TopicRepo::new(app.db.clone()).get(topic_id).await?;
            None
        };
        let (sources,limited)=store::evidence_graph::topic_sources(&app.db,topic_id,ranked).await?;
        Ok(graph::results::assemble(sources,limited))
    }
}

json_server! {
    /// Returns topic papers with ready body text independently of graph filters.
    fn graph_comparison_candidates(topic_id:TopicId)->Vec<PaperRef>;
    "graph_comparison_candidates" {
        let candidates=state()?.db.call(move |db|store::papers::ready_body_papers(db,topic_id,None)).await?;
        Ok(candidates.into_iter().map(|paper|PaperRef{paper_id:paper.id,title:paper.title}).collect())
    }
}

/// Changes to visibility survive automatic recomputation.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Override {
    #[serde(alias = "Hide")]
    Hide,
    #[serde(alias = "Remove")]
    Remove,
    #[serde(alias = "Restore")]
    Restore,
}

json_server! {
    /// Return the visible subgraph and degrees within it.
    fn get_graph(topic_id:TopicId,filter:GraphFilter)->GraphView;
    "get_graph" {
        use std::collections::HashMap;
        if filter.year_range.is_some_and(|(a,b)|a>b){return Err(AppError::validation("year_range","Enter the earlier year first."))}
        let app=state()?;
        let repo=ConnectionRepo::new(app.db.clone());
        if repo.needs_refresh(topic_id).await? || repo.needs_layout(topic_id).await? {
            graph::connections::rebuild(&app.db,topic_id,app.graph_limit().await?).await?;
        }
        let mut view=repo.view(topic_id).await?;
        if let Some(author)=filter.author.map(|s|normalize_name(&s)).filter(|s|!s.is_empty()) {
            let ids=view.nodes.iter().map(|n|n.paper_id).collect::<Vec<_>>();
            let names=AuthorRepo::new(app.db).authors_of_many(&ids).await?;
            view.nodes.retain(|n|names.get(&n.paper_id).is_some_and(|names|names.iter().any(|name|normalize_name(name).contains(&author))));
        }
        if let Some((a,b))=filter.year_range{
            view.nodes.retain(|n| n.year.is_some_and(|year|(a..=b).contains(&year)));
        }
        let mut degree:HashMap<_,_>=view.nodes.iter().map(|n|(n.paper_id,0u32)).collect();
        view.edges.retain(|e|{
            if filter.kinds.as_ref().is_some_and(|kinds|!kinds.contains(&e.kind)){return false}
            let [Some(a),Some(b)]=degree.get_disjoint_mut([&e.from,&e.to]) else{return false};
            *a=a.saturating_add(1);
            *b=b.saturating_add(1);
            true
        });
        for n in &mut view.nodes {n.degree=degree.get(&n.paper_id).copied().unwrap_or_default();}
        Ok(view)
    }
}

json_server! {
    /// Allow the user to restore a suppressed connection.
    fn suppressed_connections(topic_id:TopicId)->Vec<GraphEdge>;
    "suppressed_connections" {
        Ok(ConnectionRepo::new(state()?.db).suppressed(topic_id).await?)
    }
}

json_server! {
    /// Generate missing explanations under a lock, checking the cache again inside.
    fn get_connection(connection_id:ConnectionId,expected:Option<GraphEdgeIdentity>)->ConnectionDetail;
    "get_connection" {
        let state=state()?;
        let repo=ConnectionRepo::new(state.db.clone());
        let detail=if let Some(expected)=expected {
            if expected.connection_id!=connection_id {return Err(AppError::not_found("connection"))}
            repo.detail_scoped(expected).await?
        } else {
            repo.detail(connection_id).await?.1
        };
        if !matches!(detail.evidence,domain::dto::ConnectionEvidence::Similar{description:None,..}){
            return Ok(detail)
        }
        let _guard=state.description_lock.lock().await;
        state.ask_service().await?.describe_connection(connection_id,expected).await
    }
}

json_server! {
    /// Page the current bibliography records backing a visible shared-reference edge.
    fn get_shared_references(expected:GraphEdgeIdentity,offset:u32,limit:Option<u32>)->SharedReferencePage;
    "get_shared_references" {
        if limit.is_some_and(|limit|!(1..=50).contains(&limit)) {
            return Err(AppError::validation("limit","Choose a page size from 1 to 50."))
        }
        Ok(ConnectionRepo::new(state()?.db).shared_references(expected,offset,limit).await?)
    }
}

json_server! {
    /// Add an annotated manual connection between papers in this topic.
    fn add_connection(topic_id:TopicId,from:PaperId,to:PaperId,label:String,note:Option<String>,directed:bool)->ConnectionId;
    "add_connection" {
        if from==to{return Err(AppError::validation("to","Choose a different paper."))}
        Ok(ConnectionRepo::new(state()?.db).add(topic_id,from,to,ConnectionLabel::new(&label)?,note,directed).await?)
    }
}

json_server! {
    /// Change a manual connection.
    fn update_connection(connection_id:ConnectionId,label:String,note:Option<String>,directed:bool)->();
    "update_connection" {
        Ok(ConnectionRepo::new(state()?.db).update(connection_id,ConnectionLabel::new(&label)?,note,directed).await?)
    }
}

json_server! {
    /// Delete a manual connection.
    fn delete_connection(connection_id:ConnectionId)->();
    "delete_connection" {
        Ok(ConnectionRepo::new(state()?.db).delete(connection_id).await?)
    }
}

json_server! {
    /// Suppress or restore an automatic connection.
    fn override_connection(connection_id:ConnectionId,action:Override)->();
    "override_connection" {
        let value=match action{
            Override::Hide=>Some(ConnectionOverrideAction::Hidden),
            Override::Remove=>Some(ConnectionOverrideAction::Removed),
            Override::Restore=>None,
        };
        Ok(ConnectionRepo::new(state()?.db).set_override(connection_id,value).await?)
    }
}

json_server! {
    /// Fix one paper at its dragged graph position.
    fn pin_node(topic_id:TopicId,paper_id:PaperId,x:f64,y:f64)->();
    "pin_node" {
        if ![x,y].into_iter().all(|v|v.abs()<=1_000_000.){return Err(AppError::validation("position","Choose a position inside the graph."))}
        Ok(ConnectionRepo::new(state()?.db).pin(topic_id,paper_id,Some((x,y))).await?)
    }
}

json_server! {
    /// Let the layout move a paper again.
    fn unpin_node(topic_id:TopicId,paper_id:PaperId)->();
    "unpin_node" {
        Ok(ConnectionRepo::new(state()?.db).pin(topic_id,paper_id,None).await?)
    }
}
