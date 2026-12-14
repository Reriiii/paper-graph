//! Match shared works using only exact identifiers stored in topic bibliographies.

use std::collections::HashMap;

use domain::{
    ids::{PaperId, ReferenceId},
    values::{ArxivId, Doi},
};
use store::references::Reference;

#[derive(PartialEq, Eq, Hash)]
enum Identifier {
    Doi(Doi),
    Arxiv(ArxivId),
    OpenAlex(String),
}

impl Identifier {
    fn namespace(&self) -> u8 {
        match self {
            Self::Doi(_) => 0,
            Self::Arxiv(_) => 1,
            Self::OpenAlex(_) => 2,
        }
    }

    fn work_key(&self) -> String {
        match self {
            Self::Doi(id) => format!("doi:{}", id.as_str()),
            Self::Arxiv(id) => format!("arxiv:{}", id.as_str()),
            Self::OpenAlex(id) => format!("openalex:{id}"),
        }
    }
}

struct AliasNode {
    parent: usize,
    size: usize,
}

// Parent indexes are created from the length of this vector and stay in bounds
// because the forest only grows while entries are added.
fn root(forest: &mut [AliasNode], mut id: usize) -> usize {
    while id != forest[id].parent {
        let parent = forest[id].parent;
        forest[id].parent = forest[parent].parent;
        id = parent;
    }
    id
}

fn join(forest: &mut [AliasNode], first: usize, second: usize) {
    let (mut a, mut b) = (root(forest, first), root(forest, second));
    if a == b {
        return;
    }
    if forest[a].size < forest[b].size {
        std::mem::swap(&mut a, &mut b);
    }
    forest[a].size += forest[b].size;
    forest[b].parent = a;
}

#[derive(Default)]
struct AliasGroup {
    namespaces: u8,
    ambiguous: bool,
    canonical: Option<Identifier>,
}

impl AliasGroup {
    fn add(&mut self, id: Identifier) {
        let namespace = id.namespace();
        let bit = 1 << namespace;
        self.ambiguous |= self.namespaces & bit != 0;
        self.namespaces |= bit;
        if self
            .canonical
            .as_ref()
            .is_none_or(|canonical| namespace < canonical.namespace())
        {
            self.canonical = Some(id);
        }
    }

    fn work_key(&self) -> Option<String> {
        self.canonical
            .as_ref()
            .filter(|_| !self.ambiguous)
            .map(Identifier::work_key)
    }
}

struct Entry {
    group: usize,
    paper: PaperId,
    ordinal: u32,
    reference: ReferenceId,
}

#[derive(Default)]
pub(crate) struct SharedReferences {
    identifiers: HashMap<Identifier, usize>,
    forest: Vec<AliasNode>,
    entries: Vec<Entry>,
}

pub(crate) struct SharedWorks {
    pub(crate) witnesses: Vec<(PaperId, String, ReferenceId)>,
    pub(crate) counts: Vec<((PaperId, PaperId), u32)>,
}

impl SharedReferences {
    pub(crate) fn add(&mut self, reference: Reference) {
        let ids = [
            reference.doi.map(Identifier::Doi),
            reference.arxiv_id.map(Identifier::Arxiv),
            reference.openalex_id.map(Identifier::OpenAlex),
        ];
        let mut group = None;
        for identifier in ids.into_iter().flatten() {
            let id = *self.identifiers.entry(identifier).or_insert_with(|| {
                let id = self.forest.len();
                self.forest.push(AliasNode {
                    parent: id,
                    size: 1,
                });
                id
            });
            if let Some(first) = group {
                join(&mut self.forest, first, id);
            } else {
                group = Some(id);
            }
        }
        if let Some(group) = group {
            self.entries.push(Entry {
                group,
                paper: reference.citing_paper_id,
                ordinal: reference.ordinal,
                reference: reference.id,
            });
        }
    }

    pub(crate) fn finish(self) -> SharedWorks {
        let Self {
            identifiers,
            mut forest,
            mut entries,
        } = self;
        let mut groups = HashMap::<_, AliasGroup>::new();
        for (identifier, id) in identifiers {
            groups
                .entry(root(&mut forest, id))
                .or_default()
                .add(identifier);
        }
        for entry in &mut entries {
            entry.group = root(&mut forest, entry.group);
        }
        entries.sort_unstable_by_key(|e| (e.group, e.paper, e.ordinal, e.reference));
        entries.dedup_by_key(|e| (e.group, e.paper));

        let mut witnesses = Vec::with_capacity(entries.len());
        let mut counts = HashMap::<_, u32>::new();
        for group in entries.chunk_by(|a, b| a.group == b.group) {
            let Some(key) = group
                .first()
                .and_then(|first| groups.remove(&first.group))
                .and_then(|group| group.work_key())
            else {
                continue;
            };
            for (index, a) in group.iter().enumerate() {
                witnesses.push((a.paper, key.clone(), a.reference));
                for b in group.iter().skip(index + 1) {
                    *counts.entry((a.paper, b.paper)).or_default() += 1;
                }
            }
        }
        let mut counts = counts.into_iter().collect::<Vec<_>>();
        counts.sort_unstable_by_key(|&(pair, _)| pair);
        SharedWorks { witnesses, counts }
    }
}
