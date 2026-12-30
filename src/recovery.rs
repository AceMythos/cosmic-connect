use futures_util::{stream::unfold, Stream, StreamExt};
use std::time::{Duration, Instant};
use zbus::{Connection, MatchRule, MessageStream};

#[derive(Default)]
pub(crate) struct Discovery {
    next: Option<Instant>,
    retries: u8,
    last_trigger: Option<Instant>,
}

impl Discovery {
    pub fn trigger(&mut self, now: Instant, resume: bool) -> bool {
        // NetworkManager often reports site and global connectivity in one burst.
        if !resume
            && self
                .last_trigger
                .is_some_and(|t| now.duration_since(t) < Duration::from_secs(1))
        {
            return false;
        }
        self.last_trigger = Some(now);
        self.next = None;
        self.retries = 0;
        true
    }

    pub fn due(&mut self, now: Instant, online: bool, interval: Duration) -> bool {
        if online {
            self.next = None;
            self.retries = 0;
            return false;
        }
        if self.next.is_some_and(|t| now < t) {
            return false;
        }
        // Use existing five-second polls. Leave slack for variable D-Bus latency.
        let delay = if self.retries < 3 {
            self.retries += 1;
            Duration::from_secs(4)
        } else {
            interval
        };
        self.next = Some(now + delay);
        true
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Event {
    Resume,
    Connected,
}

impl Event {
    async fn subscribe(self) -> zbus::Result<MessageStream> {
        let (sender, path, interface, member) = match self {
            Self::Resume => (
                "org.freedesktop.login1",
                "/org/freedesktop/login1",
                "org.freedesktop.login1.Manager",
                "PrepareForSleep",
            ),
            Self::Connected => (
                "org.freedesktop.NetworkManager",
                "/org/freedesktop/NetworkManager",
                "org.freedesktop.NetworkManager",
                "StateChanged",
            ),
        };
        let rule = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender(sender)?
            .path(path)?
            .interface(interface)?
            .member(member)?
            .build();
        let conn = Connection::system().await?;
        MessageStream::for_match_rule(rule, &conn, None).await
    }

    pub fn listen(self) -> impl Stream<Item = Self> {
        unfold(None, move |mut stream: Option<MessageStream>| async move {
            loop {
                if stream.is_none() {
                    match self.subscribe().await {
                        Ok(s) => stream = Some(s),
                        Err(e) => {
                            log::warn!(
                                "Recovery signal unavailable: {e}; using periodic discovery"
                            );
                            tokio::time::sleep(Duration::from_secs(60)).await;
                            continue;
                        }
                    }
                }
                let Some(Ok(msg)) = stream.as_mut().unwrap().next().await else {
                    stream = None;
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    continue;
                };
                let ready = match self {
                    Self::Resume => matches!(msg.body().deserialize::<bool>(), Ok(false)),
                    Self::Connected => matches!(msg.body().deserialize::<u32>(), Ok(50 | 60 | 70)),
                };
                if ready {
                    return Some((self, stream));
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wake_and_network_ready_interrupt_backoff_and_stop_on_reconnect() {
        let mut d = Discovery::default();
        let start = Instant::now();
        let at = |n| start + Duration::from_secs(n);
        let slow = Duration::from_secs(120);
        for n in [0, 5, 10, 15] {
            assert!(d.due(at(n), false, slow));
            assert!(!d.due(at(n + 1), false, slow));
        }
        assert!(!d.due(at(20), false, slow));
        assert!(d.trigger(at(21), true));
        assert!(d.due(at(21), false, slow));
        assert!(d.trigger(at(23), false));
        assert!(d.due(at(23), false, slow));
        assert!(!d.trigger(at(23), false));
        assert!(!d.due(at(28), true, slow));
        assert!(!d.due(at(33), true, slow));
        assert!(d.due(at(34), false, slow));
    }

    #[test]
    fn long_disconnect_returns_to_normal_interval() {
        for delay in [30, 120] {
            let mut d = Discovery::default();
            let now = Instant::now();
            let interval = Duration::from_secs(delay);
            for n in [0, 5, 10, 15] {
                assert!(d.due(now + Duration::from_secs(n), false, interval));
            }
            assert!(!d.due(now + Duration::from_secs(14) + interval, false, interval));
            assert!(d.due(now + Duration::from_secs(15) + interval, false, interval));
        }
    }
}
