use crate::world::fixture::{Fail, Outcome};
use gas_core::net::{Envelope, Nonce, RETRY_MSEC};

fn counter(start: u8) -> impl FnMut() -> Option<Nonce> {
    let mut next = start;
    move || {
        next += 1;
        Some([next; 16])
    }
}

/// An authority and a client, which is peer 7 to the authority and sees the
/// authority as peer 1, after they shook hands.
fn ready_pair() -> Result<(Envelope, Envelope), Fail> {
    let (mut authority, mut client) = (Envelope::default(), Envelope::default());
    let (mut theirs, mut ours) = (counter(100), counter(0));
    let hello = client.client_hello(1, 0, &mut ours).ok_or(Fail::Missing)?;
    let challenge = authority.read(7, true, &hello, 0, &mut theirs).reply;
    let proof = client.read(1, false, &challenge.ok_or(Fail::Missing)?, 0, &mut ours);
    let ready = authority.read(7, true, &proof.reply.ok_or(Fail::Missing)?, 0, &mut theirs);
    assert!(ready.established);
    let last = client.read(1, false, &ready.reply.ok_or(Fail::Missing)?, 0, &mut ours);
    assert!(last.established);
    Ok((authority, client))
}

#[test]
fn a_handshake_makes_both_ends_ready_and_data_crosses() -> Outcome {
    let (mut authority, mut client) = ready_pair()?;
    assert!(authority.ready(7) && client.ready(1));
    assert_eq!(authority.established_peers(), [7]);
    let mut framed = Vec::new();
    assert!(client.wrap(1, b"state", &mut framed));
    let mut fresh = counter(0);
    let read = authority.read(7, true, &framed, 10, &mut fresh);
    assert_eq!(
        read.payload.map(|range| &framed[range]),
        Some(&b"state"[..])
    );
    assert!(authority.wrap(7, b"ack", &mut framed));
    let read = client.read(1, false, &framed, 10, &mut fresh);
    assert_eq!(read.payload.map(|range| &framed[range]), Some(&b"ack"[..]));
    Ok(())
}

#[test]
fn data_is_refused_before_the_handshake_and_with_a_forged_token() -> Outcome {
    let (mut authority, client) = ready_pair()?;
    let mut framed = Vec::new();
    assert!(!Envelope::default().wrap(1, b"x", &mut framed));
    assert!(client.wrap(1, b"x", &mut framed));
    let mut forged = framed.clone();
    forged[5] ^= 1;
    let mut fresh = counter(0);
    assert_eq!(
        authority.read(7, true, &forged, 0, &mut fresh).payload,
        None
    );
    // The same bytes from a peer the authority never met say nothing.
    assert_eq!(
        authority.read(9, true, &framed, 0, &mut fresh).payload,
        None
    );
    assert!(
        authority
            .read(7, true, &framed, 0, &mut fresh)
            .payload
            .is_some()
    );
    Ok(())
}

#[test]
fn a_peer_that_floods_is_cut_off_until_the_window_ends() -> Outcome {
    let (mut authority, client) = ready_pair()?;
    let mut framed = Vec::new();
    assert!(client.wrap(1, b"x", &mut framed));
    let mut fresh = counter(0);
    let taken = (0..600)
        .filter(|_| {
            authority
                .read(7, true, &framed, 5, &mut fresh)
                .payload
                .is_some()
        })
        .count();
    assert_eq!(taken, 512);
    assert!(
        authority
            .read(7, true, &framed, 1_005, &mut fresh)
            .payload
            .is_some()
    );
    Ok(())
}

#[test]
fn a_hello_is_repeated_late_and_an_unanswered_challenge_expires() -> Outcome {
    let mut client = Envelope::default();
    let mut fresh = counter(0);
    let hello = client.client_hello(1, 0, &mut fresh).ok_or(Fail::Missing)?;
    assert!(client.client_hello(1, RETRY_MSEC - 1, &mut fresh).is_none());
    assert!(client.client_hello(1, RETRY_MSEC, &mut fresh).is_some());
    let (mut authority, mut theirs) = (Envelope::default(), counter(100));
    assert!(
        authority
            .read(7, true, &hello, 0, &mut theirs)
            .reply
            .is_some()
    );
    // The proof comes after the challenge ran out: the link is forgotten.
    let late = authority.read(7, true, &[231, 2, 2], 6_000, &mut theirs);
    assert!(late.reply.is_none() && !authority.ready(7));
    // A hello that is not a nonce gets no challenge.
    assert!(
        authority
            .read(8, true, &[231, 2, 0, 1], 0, &mut theirs)
            .reply
            .is_none()
    );
    Ok(())
}
