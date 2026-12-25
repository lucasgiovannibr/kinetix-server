// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! A simulated client going through the login handshake.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::{sync::Arc, time::Duration};

use kinetix_net::{Connection, ConnectionError, HandshakeConfig, accept};
use kinetix_protocol::{
    Cipher, FrameError, GameLogin, LoginError, Reader, RsaKey, Writer, XteaKey, body_length,
    login_refused, open_plain, seal_plain,
};
use rsa::{BoxedUint, PrivateKey, PublicKey, hazmat, pkcs1::EncodeRsaPrivateKey};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    task::JoinHandle,
};

const KEY: XteaKey = XteaKey([11, 22, 33, 44]);

type Accepted = Result<(GameLogin, Connection), ConnectionError>;

async fn connect(deadline: Duration) -> (TcpStream, PublicKey, JoinHandle<Accepted>) {
    let private = PrivateKey::new(&mut rand::rng(), 1024).unwrap();
    let pem = private.to_pkcs1_pem(Default::default()).unwrap();
    let config = Arc::new(HandshakeConfig {
        rsa: RsaKey::from_pem(&pem).unwrap(),
        world_name: "Kinetix".into(),
        deadline,
    });
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        accept(stream, &config).await
    });
    let client = TcpStream::connect(address).await.unwrap();
    (client, private.to_public_key(), server)
}

async fn read_message(client: &mut TcpStream) -> Vec<u8> {
    let mut header = [0; 2];
    client.read_exact(&mut header).await.unwrap();
    let mut body = vec![0; body_length(header)];
    client.read_exact(&mut body).await.unwrap();
    body
}

/// Reads the challenge and builds the login message the 15.40 client sends.
async fn login_message(client: &mut TcpStream, public: &PublicKey, answer_offset: u32) -> Vec<u8> {
    let body = read_message(client).await;
    let mut challenge = Reader::new(open_plain(&body).unwrap());
    assert_eq!(challenge.u8().unwrap(), 0x1F);
    let (timestamp, random) = (challenge.u32().unwrap(), challenge.u8().unwrap());

    let mut secret = Writer::new(0);
    for part in KEY.0 {
        secret.u32(part);
    }
    secret.u8(0).text("token").text("Knight Árvore");
    secret.u32(timestamp.wrapping_add(answer_offset)).u8(random);
    let mut secret = secret.into_bytes();
    secret.resize(128, 0);
    let number = BoxedUint::from_be_slice(&secret, 1024).unwrap();
    let block = hazmat::rsa_encrypt(public, &number).unwrap().to_be_bytes();

    let mut login = Writer::new(0x0A);
    login.u16(2).u16(1540).u32(1540);
    login.text("1540").text("assets").u8(0);
    let mut login = login.into_bytes();
    login.extend_from_slice(&block);
    seal_plain(&login).unwrap()
}

#[tokio::test]
async fn a_client_logs_in_and_both_sides_talk_encrypted() {
    let (mut client, public, server) = connect(Duration::from_secs(10)).await;
    let message = login_message(&mut client, &public, 0).await;
    client.write_all(&message).await.unwrap();

    let (login, mut connection) = server.await.unwrap().unwrap();
    assert_eq!(login.character, "Knight Árvore");
    assert_eq!(login.session.0, "token");
    assert!(login.is_supported_version());
    assert!(!format!("{login:?}").contains("token"));

    let mut cipher = Cipher::new(KEY);
    client
        .write_all(&cipher.seal(&[0x1D]).unwrap())
        .await
        .unwrap();
    assert_eq!(connection.incoming.receive().await.unwrap(), [0x1D]);

    connection
        .outgoing
        .send(&login_refused("Not yet"))
        .await
        .unwrap();
    let mut body = read_message(&mut client).await;
    let mut reply = Reader::new(cipher.open(&mut body).unwrap());
    assert_eq!(reply.u8().unwrap(), 0x14);
    assert_eq!(reply.text().unwrap(), "Not yet");
}

#[tokio::test]
async fn the_world_name_line_is_accepted_only_for_this_world() {
    let (mut client, public, server) = connect(Duration::from_secs(10)).await;
    let mut message = login_message(&mut client, &public, 0).await;
    message[2..6].fill(0);
    client.write_all(b"KINETIX\n").await.unwrap();
    client.write_all(&message).await.unwrap();
    assert!(server.await.unwrap().is_ok());

    let (mut client, _, server) = connect(Duration::from_secs(10)).await;
    client.write_all(b"Another\n").await.unwrap();
    let error = server.await.unwrap().unwrap_err();
    assert!(matches!(error, ConnectionError::WrongWorld));
}

#[tokio::test]
async fn a_browser_is_told_apart_from_a_client_of_another_world() {
    let requests: [&[u8]; 2] = [
        b"GET / HTTP/1.1\r\nHost: 127.0.0.1:7172\r\n\r\n",
        &[0x16, 0x03, 0x01, 0x02, 0x00, 0x01, 0x00, 0x01, 0xFC, 0x03],
    ];
    for request in requests {
        let (mut client, _, server) = connect(Duration::from_secs(10)).await;
        client.write_all(request).await.unwrap();
        let error = server.await.unwrap().unwrap_err();
        assert!(matches!(error, ConnectionError::Browser), "{error}");
    }
}

#[tokio::test]
async fn an_old_challenge_is_refused() {
    let (mut client, public, server) = connect(Duration::from_secs(10)).await;
    let message = login_message(&mut client, &public, 1).await;
    client.write_all(&message).await.unwrap();
    let error = server.await.unwrap().unwrap_err();
    assert!(matches!(
        error,
        ConnectionError::Login(LoginError::WrongChallenge)
    ));
}

#[tokio::test]
async fn garbage_and_silence_end_the_connection() {
    let (mut client, _, server) = connect(Duration::from_secs(10)).await;
    client.write_all(&[1, 0]).await.unwrap();
    client.write_all(&[7; 12]).await.unwrap();
    let error = server.await.unwrap().unwrap_err();
    assert!(matches!(
        error,
        ConnectionError::Frame(FrameError::InvalidChecksum)
    ));

    let (_client, _, server) = connect(Duration::from_millis(50)).await;
    let error = server.await.unwrap().unwrap_err();
    assert!(matches!(error, ConnectionError::TimedOut));
}
