use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::response::Response;
use futures_util::{SinkExt, StreamExt};
use tokio::time::{interval, Duration, MissedTickBehavior};

use crate::realtime::events::ServerEvent;
use crate::state::AppState;

pub async fn ws_handler(ws: WebSocketUpgrade, State(state): State<AppState>) -> Response {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

enum Outgoing {
    Event(ServerEvent),
    Resync,
    Ping,
}

async fn handle_socket(socket: WebSocket, state: AppState) {
    let (mut sender, mut receiver) = socket.split();
    let mut rx = state.events.subscribe();

    let hello = serde_json::json!({
        "type": "hello",
        "data": { "protocol_version": 1 }
    });
    if sender
        .send(Message::Text(hello.to_string().into()))
        .await
        .is_err()
    {
        return;
    }

    let mut ping = interval(Duration::from_secs(30));
    ping.set_missed_tick_behavior(MissedTickBehavior::Delay);
    ping.tick().await;

    loop {
        let outgoing = tokio::select! {
            event = rx.recv() => match event {
                Ok(event) => Some(Outgoing::Event(event)),
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => Some(Outgoing::Resync),
                Err(tokio::sync::broadcast::error::RecvError::Closed) => None,
            },
            incoming = receiver.next() => match incoming {
                Some(Ok(Message::Close(_))) | None => break,
                Some(Ok(_)) => continue,
                Some(Err(_)) => break,
            },
            _ = ping.tick() => Some(Outgoing::Ping),
        };

        let Some(outgoing) = outgoing else {
            break;
        };

        let message = match outgoing {
            Outgoing::Event(event) => Message::Text(event.to_frame().to_string().into()),
            Outgoing::Resync => {
                Message::Text(ServerEvent::Resync.to_frame().to_string().into())
            }
            Outgoing::Ping => Message::Ping(Default::default()),
        };

        if sender.send(message).await.is_err() {
            break;
        }
    }
}
