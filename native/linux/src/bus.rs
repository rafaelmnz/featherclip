use futures_lite::future::block_on;
use serde::Serialize;
use std::time::Duration;
use zbus::{DynamicType, connection::Builder, object_server::Interface, wire::DynamicDeserialize};

pub use zbus::Connection;

pub fn session(timeout: Option<Duration>) -> zbus::Result<Connection> {
    let mut builder = Builder::session();
    if let Some(timeout) = timeout {
        builder = builder.method_timeout(timeout);
    }
    block_on(builder.build())
}

pub fn serve(
    name: &'static str,
    path: &'static str,
    interface: impl Interface,
    timeout: Duration,
) -> zbus::Result<Connection> {
    // Keep the connection on zbus's helper thread so it serves requests after build returns.
    block_on(
        Builder::session()
            .name(name)
            .serve_at(path, interface)
            .method_timeout(timeout)
            .build(),
    )
}

pub struct Proxy(zbus::Proxy<'static>);

impl Proxy {
    pub fn new(
        connection: &Connection,
        destination: &'static str,
        path: &'static str,
        interface: &'static str,
    ) -> zbus::Result<Self> {
        block_on(zbus::Proxy::new_owned(
            connection.clone(),
            destination,
            path,
            interface,
        ))
        .map(Self)
    }

    pub fn call<B, R>(&self, method: &str, body: &B) -> zbus::Result<R>
    where
        B: Serialize + DynamicType,
        R: for<'d> DynamicDeserialize<'d>,
    {
        block_on(self.0.call(method, body))
    }
}
