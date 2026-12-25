//! Pairing without passing codes back and forth. Once both PCs connect the same way, the guest's Kinlink brings its
//! response to the inviter over that connection and takes the receipt back, so the invite is the only thing people copy.
//! Nothing about trust changes: the codes are the same, and only the ten digits that two people compare decide. When it
//! doesn't work, for example with an older friend, the codes are still there to copy.
use super::*;
use std::time::Duration;
use tokio::time::timeout;

/// A response is one code of at most this many characters.
const RESPONSE: usize = 2048;
/// Two values of 64 digits and a point.
const RECEIPT: usize = 129;

/// The guest's side. Answers with the digits, like `reveal`.
pub(crate) async fn window(ep: &Endpoint, s: &Shared) -> Result<Value> {
    let (addr, response) = s.lock().unwrap().knock()?;
    ensure!(standing::relay_ready(ep, s).await, Reason::RelayUnreachable);
    let receipt = timeout(Duration::from_secs(10), async {
        let c = ep.connect(addr, wire::PAIR).await?;
        let (mut tx, mut rx) = c.open_bi().await?;
        tx.write_all(response.as_bytes()).await?;
        tx.finish()?;
        let receipt = String::from_utf8(rx.read_to_end(RECEIPT).await?)?;
        c.close(0u32.into(), b"");
        Ok::<_, anyhow::Error>(receipt)
    })
    .await
    .map_err(|_| Reason::Offline)?
    .map_err(|_| Reason::Offline)?;
    s.lock().unwrap().knock_answered(&response, &receipt)
}
/// The inviter's side. Everyone but the holder of the open invite gets silence, and there is one answer for each invite.
pub(crate) async fn serve(c: Connection, s: Shared) -> Result<()> {
    let id = c.remote_id().to_string();
    let done = timeout(Duration::from_secs(10), async {
        {
            let mut st = s.lock().unwrap();
            ensure!(st.pair.open() || st.pair.waiting(), "not expected");
            ensure!(st.charge("knock".into(), 30), "too many");
        }
        let (mut tx, mut rx) = c.accept_bi().await?;
        ensure!(!rx.is_0rtt(), "early data");
        let said = String::from_utf8(rx.read_to_end(RESPONSE).await?)?;
        let receipt = s.lock().unwrap().knocked(&id, &said)?;
        tx.write_all(receipt.as_bytes()).await?;
        tx.finish()?;
        c.closed().await;
        Ok::<_, anyhow::Error>(())
    })
    .await
    .map_err(anyhow::Error::from)
    .and_then(|r| r);
    c.close(0u32.into(), b"");
    if done.is_err() {
        s.lock().unwrap().denial(&id, "pairing", &[], "not expected")?;
    }
    done
}
