// SPDX-License-Identifier: Apache-2.0
//! Name lookup, held to what the run was granted.
//!
//! wasmtime opens lookup for every name or for none. A run granted
//! `api.example.com:443` needs that one name looked up and no other: a lookup
//! is itself a message to the outside, and it can carry what the guest was
//! given no destination for. This stands in front of wasmtime's
//! `wasi:sockets/ip-name-lookup`, 0.2 and 0.3 alike: it refuses a name the
//! request does not let be looked up, records the decision, and hands every
//! other call on unchanged.

use std::net::IpAddr;
use std::sync::Arc;

use serde_json::Value;
use wasmtime::component::{Accessor, HasData, Linker, Resource};
use wasmtime_wasi::sockets::{WasiSockets, WasiSocketsCtxView, WasiSocketsView};

use super::outbound::Audit;
use super::ComponentCtx;

/// Which names a guest may look up: any, or the ones the request lists.
pub(super) struct Lookups {
    any: bool,
    names: Vec<String>,
    audit: Option<Arc<Audit>>,
}

impl Lookups {
    pub(super) fn of(request: &Value, audit: Option<Arc<Audit>>) -> Arc<Lookups> {
        let net = &request["net"];
        let any = net["mode"] == "all" || net["lookup"]["any"].as_bool().unwrap_or(false);
        let names = net["lookup"]["names"].as_array().into_iter().flatten().filter_map(Value::as_str).map(plain).collect();
        Arc::new(Lookups { any, names, audit })
    }

    /// Decides one lookup and records it. An address written out is not a
    /// lookup — nothing is asked of anyone — and where it may be connected
    /// to is the socket check's to say.
    fn admits(&self, name: &str) -> bool {
        if name.trim_start_matches('[').trim_end_matches(']').parse::<IpAddr>().is_ok() {
            return true;
        }
        let admitted = self.any || self.names.contains(&plain(name));
        if let Some(audit) = &self.audit {
            audit.lookup(name, admitted);
        }
        admitted
    }
}

/// A name as it is compared: without case, and without the root's dot.
fn plain(name: &str) -> String {
    name.trim_end_matches('.').to_ascii_lowercase()
}

/// wasmtime's own sockets, with the run's lookups beside them.
pub(super) struct Guarded;

impl HasData for Guarded {
    type Data<'a> = View<'a>;
}

pub(super) struct View<'a> {
    lookups: Arc<Lookups>,
    sockets: WasiSocketsCtxView<'a>,
}

fn view(ctx: &mut ComponentCtx) -> View<'_> {
    View { lookups: ctx.lookups.clone(), sockets: ctx.sockets() }
}

/// Puts the guard in place of the `ip-name-lookup` wasmtime linked.
pub(super) fn guard(linker: &mut Linker<ComponentCtx>, p2: bool, p3: bool) -> wasmtime::Result<()> {
    linker.allow_shadowing(true);
    if p2 {
        wasmtime_wasi::p2::bindings::sockets::ip_name_lookup::add_to_linker::<ComponentCtx, Guarded>(linker, view)?;
    }
    if p3 {
        wasmtime_wasi::p3::bindings::sockets::ip_name_lookup::add_to_linker::<ComponentCtx, Guarded>(linker, view)?;
    }
    linker.allow_shadowing(false);
    Ok(())
}

mod p2 {
    use wasmtime_wasi::p2::bindings::sockets::ip_name_lookup::{self, HostResolveAddressStream, ResolveAddressStream};
    use wasmtime_wasi::p2::bindings::sockets::network::{self, ErrorCode, IpAddress, Network};
    use wasmtime_wasi::p2::{DynPollable, SocketError};

    use super::{Resource, View};

    impl ip_name_lookup::Host for View<'_> {
        fn resolve_addresses(&mut self, network: Resource<Network>, name: String) -> Result<Resource<ResolveAddressStream>, SocketError> {
            if !self.lookups.admits(&name) {
                return Err(ErrorCode::AccessDenied.into());
            }
            ip_name_lookup::Host::resolve_addresses(&mut self.sockets, network, name)
        }
    }

    impl HostResolveAddressStream for View<'_> {
        fn resolve_next_address(&mut self, stream: Resource<ResolveAddressStream>) -> Result<Option<IpAddress>, SocketError> {
            HostResolveAddressStream::resolve_next_address(&mut self.sockets, stream)
        }

        fn subscribe(&mut self, stream: Resource<ResolveAddressStream>) -> wasmtime::Result<Resource<DynPollable>> {
            HostResolveAddressStream::subscribe(&mut self.sockets, stream)
        }

        async fn drop(&mut self, stream: Resource<ResolveAddressStream>) -> wasmtime::Result<()> {
            HostResolveAddressStream::drop(&mut self.sockets, stream).await
        }
    }

    // The interface is linked together with the `network` it names its
    // errors and its capability by; those are wasmtime's own, passed on.
    impl network::Host for View<'_> {
        fn convert_error_code(&mut self, error: SocketError) -> wasmtime::Result<ErrorCode> {
            network::Host::convert_error_code(&mut self.sockets, error)
        }

        fn network_error_code(&mut self, error: Resource<wasmtime::Error>) -> wasmtime::Result<Option<ErrorCode>> {
            network::Host::network_error_code(&mut self.sockets, error)
        }
    }

    impl network::HostNetwork for View<'_> {
        fn drop(&mut self, network: Resource<Network>) -> wasmtime::Result<()> {
            network::HostNetwork::drop(&mut self.sockets, network)
        }
    }
}

mod p3 {
    use wasmtime_wasi::p3::bindings::sockets::ip_name_lookup::{ErrorCode, Host, HostWithStore};
    use wasmtime_wasi::p3::bindings::sockets::types::IpAddress;

    use super::{Accessor, ComponentCtx, Guarded, View, WasiSockets, WasiSocketsView};

    impl HostWithStore<ComponentCtx> for Guarded {
        async fn resolve_addresses(store: &Accessor<ComponentCtx, Self>, name: String) -> wasmtime::Result<Result<Vec<IpAddress>, ErrorCode>> {
            if !store.with(|mut access| access.get().lookups.admits(&name)) {
                return Ok(Err(ErrorCode::AccessDenied));
            }
            let sockets = store.with_getter::<WasiSockets>(<ComponentCtx as WasiSocketsView>::sockets);
            <WasiSockets as HostWithStore<ComponentCtx>>::resolve_addresses(&sockets, name).await
        }
    }

    impl Host for View<'_> {}
}
