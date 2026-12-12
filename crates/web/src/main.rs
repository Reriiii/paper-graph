#[cfg(feature = "ssr")]
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::{io, net::Ipv4Addr};

    use axum::Router;
    use leptos::{config::get_configuration, logging::log};
    use leptos_axum::{LeptosRoutes, file_and_error_handler, generate_route_list};
    use paper_graph_web::app::{App, shell};
    use tokio::net::TcpListener;

    let options = get_configuration(None)?.leptos_options;
    let address = options.site_addr;
    if address.ip() != Ipv4Addr::LOCALHOST {
        return Err(
            io::Error::new(io::ErrorKind::InvalidInput, "site-addr must use 127.0.0.1").into(),
        );
    }

    let routes = generate_route_list(App);
    let app = Router::new()
        .leptos_routes(&options, routes, {
            let options = options.clone();
            move || shell(options.clone())
        })
        .fallback(file_and_error_handler(shell))
        .with_state(options);

    let listener = TcpListener::bind(address).await?;
    log!("Listening on http://{}", listener.local_addr()?);
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(not(feature = "ssr"))]
fn main() {}
