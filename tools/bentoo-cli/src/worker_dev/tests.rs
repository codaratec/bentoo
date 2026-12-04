// SPDX-License-Identifier: MIT
use super::*;
use std::net::TcpStream;
use tungstenite::{Message, WebSocket};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}
fn next(socket: &mut WebSocket<TcpStream>) -> Value {
    for _ in 0..16 {
        match socket.read().unwrap() {
            Message::Text(text) => return serde_json::from_str(text.as_str()).unwrap(),
            Message::Ping(_) | Message::Pong(_) => continue,
            other => panic!("unexpected native relay frame {other:?}"),
        }
    }
    panic!("native relay sent no JSON frame")
}
fn socket(address: SocketAddr) -> WebSocket<TcpStream> {
    let stream = TcpStream::connect_timeout(&address, Duration::from_secs(5)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let (socket, response) = tungstenite::client(
        format!("ws://{address}/d/rNative19?tok=native_token_19"),
        stream,
    )
    .unwrap();
    assert_eq!(response.status().as_u16(), 101);
    socket
}
#[test]
#[ignore = "requires the SRI-pinned native Worker SDK and native compiler"]
fn native_original_relay_persists_websocket_ops_and_binary_r2_across_restart() {
    let root = root();
    let path = root.join("tools/bentoo-cli/.cache").join(format!(
        "w19s-{}",
        &crate::script_tests::terminal_registration_token().unwrap()[..8]
    ));
    let args = vec![
        "worker-dev".into(),
        "--service".into(),
        "sync".into(),
        "--state".into(),
        path.to_str().unwrap().into(),
        "--port".into(),
        "0".into(),
        "--no-download".into(),
    ];
    let options = options::Options::parse(&args, &root).unwrap();
    let tool = crate::worker_tools::prepare(&root, true).unwrap();
    let builder = build::Builder::new(&root, false).unwrap();
    let state = state::State::open(&options).unwrap();
    let cancel = AtomicBool::new(false);
    let generation = generation(&options, &state, &builder, &cancel).unwrap();
    let address = address(&options).unwrap();
    let mut worker = start(&options, &state, &tool, &generation, address, &cancel).unwrap();
    let mut ws = socket(address);
    let ready = next(&mut ws);
    assert_eq!(ready["ctl"], "ready");
    assert_eq!(ready["q"], 0);
    assert_eq!(ready["v"], 2);
    ws.send(Message::Text(
        json!({"p":1,"i":"AQID","d":"opaque-ciphertext-中文"})
            .to_string()
            .into(),
    ))
    .unwrap();
    let ack = next(&mut ws);
    assert_eq!(ack, json!({"ctl":"ack","q":1}));
    ws.close(None).unwrap();
    drop(ws);
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let blob = format!("http://{address}/b/rNative19/opaque_blob_key_19?tok=native_token_19");
    let bytes = vec![0, 255, 1, 128, 10, 13, 240];
    let response = client.put(&blob).body(bytes.clone()).send().unwrap();
    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(
        serde_json::from_slice::<Value>(&response.bytes().unwrap()).unwrap(),
        json!({"stored":bytes.len()})
    );
    assert_eq!(
        client.get(&blob).send().unwrap().bytes().unwrap().as_ref(),
        bytes
    );
    assert_eq!(client.head(&blob).send().unwrap().status().as_u16(), 200);
    let response = client.put(&blob).body(bytes.clone()).send().unwrap();
    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(
        serde_json::from_slice::<Value>(&response.bytes().unwrap()).unwrap(),
        json!({"deduped":true,"size":bytes.len()})
    );
    assert_eq!(
        client
            .get(blob.replace("native_token_19", "incorrect_token"))
            .send()
            .unwrap()
            .status()
            .as_u16(),
        403
    );
    worker.stop().unwrap();
    assert!(TcpStream::connect_timeout(&address, Duration::from_millis(300)).is_err());
    let namespace = state.namespace().to_owned();
    drop(state);
    let state = state::State::open(&options).unwrap();
    assert_eq!(state.namespace(), namespace);
    let mut restarted = start(&options, &state, &tool, &generation, address, &cancel).unwrap();
    let mut ws = socket(address);
    assert_eq!(
        next(&mut ws),
        json!({"q":1,"i":"AQID","d":"opaque-ciphertext-中文"})
    );
    let ready = next(&mut ws);
    assert_eq!(ready["ctl"], "ready");
    assert_eq!(ready["q"], 1);
    assert_eq!(
        client.get(&blob).send().unwrap().bytes().unwrap().as_ref(),
        bytes
    );
    ws.close(None).unwrap();
    drop(ws);
    restarted.stop().unwrap();
    assert!(TcpStream::connect_timeout(&address, Duration::from_millis(300)).is_err());
    state.check().unwrap();
    tool.verify().unwrap();
    // A retained generation must be launchable without consulting mutable
    // current source; its frozen bytes must still match the recorded digest.
    let original = fs::read(&generation.config).unwrap();
    fs::write(&generation.config, b"not the approved native configuration").unwrap();
    assert!(start(&options, &state, &tool, &generation, address, &cancel).is_err());
    fs::write(&generation.config, original).unwrap();
    state.check().unwrap();
}
