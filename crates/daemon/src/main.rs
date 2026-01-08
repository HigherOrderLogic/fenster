mod listener;
mod wl;

use std::{env::args_os, io::ErrorKind as IoErrorKind, os::unix::net::UnixListener, thread::available_parallelism};

use anyhow::{Context, Error as AnyError};
use async_fs::create_dir_all;
use async_global_executor::{GlobalExecutorConfig, block_on, init_with_config};
use async_io::Async;
use fenster_common::{paths::get_socket_path, utils::get_log_level};
use futures_util::future::select;
use tracing_subscriber::{EnvFilter, fmt as fmt_subscriber};
use wayland_client::{Connection, globals::registry_queue_init};

use crate::{listener::start_listener, wl::State};

fn main() -> Result<(), AnyError> {
  fmt_subscriber()
    .with_env_filter(
      EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| format!("{}={}", env!("CARGO_BIN_NAME"), get_log_level(args_os().skip(1))).into()),
    )
    .init();

  init_with_config(GlobalExecutorConfig::default().with_max_threads(available_parallelism().map_or(1, |n| n.get())));
  block_on(async_main())
}

async fn async_main() -> Result<(), AnyError> {
  let conn = Connection::connect_to_env().context("failed to connect to wayland server")?;
  let (globals, mut event_queue) = registry_queue_init(&conn).context("failed to init registry")?;
  let handle = event_queue.handle();
  let output_manager = globals.bind(&handle, 4..=4, ()).context("failed to bind proxy")?;

  let mut state = State {
    conn,
    handle,
    output_heads: Default::default(),
    output_manager,
    output_manager_serial: Default::default(),
    output_manager_finished: false,
  };

  if let Err(e) = event_queue.roundtrip(&mut state) {
    tracing::warn!("failed to roundtrip: {}", e);
  }

  let socket_path = get_socket_path();
  if let Some(socket_dir) = socket_path.parent()
    && !socket_dir.exists()
  {
    create_dir_all(socket_dir)
      .await
      .context("failed to create socket dir")?;
  }

  let socket_loop = Box::pin(async {
    loop {
      let listener = match Async::<UnixListener>::bind(socket_path.to_path_buf()) {
        Ok(l) => l,
        Err(e) => {
          if e.kind() == IoErrorKind::AlreadyExists {
            tracing::error!("socket already exist at {}", socket_path.display());
            break;
          } else {
            tracing::error!("failed to create socket: {}", e);
            continue;
          }
        }
      };
      if let Err(e) = start_listener(listener).await {
        tracing::error!("error while listening to client: {}", e)
      }
    }
  });
  let wayland_loop = Box::pin(async {
    loop {
      if let Err(e) = state.dispatch(&mut event_queue).await {
        tracing::warn!("failed to dispatch events: {}", e);
        break;
      }
    }
  });

  select(socket_loop, wayland_loop).await;

  Ok(())
}
