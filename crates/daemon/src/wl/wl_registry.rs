use wayland_client::{
  Connection, Dispatch, Proxy, QueueHandle, globals::GlobalListContents, protocol::wl_registry::WlRegistry,
};

use super::State;

impl Dispatch<WlRegistry, GlobalListContents> for State {
  fn event(
    _: &mut Self,
    _: &WlRegistry,
    _: <WlRegistry as Proxy>::Event,
    _: &GlobalListContents,
    _: &Connection,
    _: &QueueHandle<Self>,
  ) {
  }
}
