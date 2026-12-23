//! Listening on a port without giving up: another program may hold it for a moment (a copy of Streamerz
//! that is closing, one that started first), and a connection that can't be taken is no reason to spin.

use std::net::SocketAddr;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};

/// The longest wait between two tries to take a port.
const LONGEST: u64 = 30;

/// Takes a port with `bind`, trying again until it works. `taken` hears why the first time only.
pub async fn until_bound<T>(
    mut bind: impl AsyncFnMut() -> std::io::Result<T>,
    mut taken: impl FnMut(&std::io::Error),
) -> T {
    let mut tries = 0;
    loop {
        match bind().await {
            Ok(bound) => return bound,
            Err(error) if tries == 0 => taken(&error),
            Err(_) => {}
        }
        tokio::time::sleep(crate::http::reconnect_delay(&mut tries, LONGEST)).await;
    }
}

/// The next connection. One that fails (too many files open, a client gone already) is passed over after
/// a short wait: the error would come again at once.
pub async fn accept(listener: &TcpListener) -> (TcpStream, SocketAddr) {
    loop {
        match listener.accept().await {
            Ok((stream, peer)) => {
                keep_alive(&stream);
                return (stream, peer);
            }
            Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
        }
    }
}

/// Has the system notice when the other side is gone without a word (its computer lost power or the
/// network): the connection then ends as any other, within about a minute. The system does the asking,
/// so nothing here wakes up for it. Connections within this computer always end by themselves.
pub fn keep_alive(stream: &TcpStream) {
    if stream.peer_addr().is_ok_and(|peer| peer.ip().is_loopback()) {
        return;
    }
    let socket = socket2::SockRef::from(stream);
    let every = socket2::TcpKeepalive::new()
        .with_time(Duration::from_secs(30))
        .with_interval(Duration::from_secs(10))
        .with_retries(3);
    let _ = socket.set_tcp_keepalive(&every);
    // The same for what was sent and never confirmed, which would be sent again for a quarter of an hour.
    #[cfg(target_os = "linux")]
    let _ = socket.set_tcp_user_timeout(Some(Duration::from_secs(60)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_held_by_another_program_is_taken_once_it_is_free() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let other = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let address = other.local_addr().unwrap();
            let told = std::cell::Cell::new(0);
            let ours = until_bound(async || TcpListener::bind(address).await, |_| told.set(told.get() + 1));
            tokio::pin!(ours);
            assert!(tokio::time::timeout(Duration::from_millis(50), &mut ours)
                .await
                .is_err());
            drop(other);
            let ours = tokio::time::timeout(Duration::from_secs(5), ours).await.unwrap();
            assert_eq!(ours.local_addr().unwrap(), address);
            assert_eq!(told.get(), 1, "said once, not at every try");
        });
    }
}
