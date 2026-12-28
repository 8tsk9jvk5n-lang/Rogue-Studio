//! The whole way against a real Rogue ID and the real online backups:
//!
//!   cargo run -p rogue-studio-account --example walk -- <Rogue ID> <online backups>
//!
//! Prints the address to open in a browser, waits, and then uses everything once.

use rogue_studio_account::{Addresses, Error, Online, SignIn, refresh, sign_out, who};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let at = Addresses::new(args.next().as_deref(), args.next().as_deref()).ok_or("two addresses, with https:// (or this computer)")?;
    let sign_in = SignIn::start(&at).await?;
    println!("OPEN {}", sign_in.url);
    let (person, tokens) = sign_in.finish(std::time::Duration::from_secs(120)).await?;
    println!("signed in as {} ({})", person.name, person.sub);

    let backup = |app: &str| serde_json::json!({"format": "rogue-studio.backup", "version": 1, "schema": 14, "app": app, "createdAt": 1, "viewers": false, "tables": {"profiles": []}, "plugins": []}).to_string();
    let o = Online { at: &at, access: &tokens.access };
    println!("had {}", o.list().await?.len());
    match o.ahead().await? {
        None => println!("coming up: not switched on"),
        Some(l) => l.iter().for_each(|a| println!("coming up: {} | {} | {} | {}", a.name, a.title, a.why, a.url)),
    }
    for i in 0..6 {
        o.add(backup(&format!("0.1.{i}"))).await?;
    }
    let list = o.list().await?;
    println!("kept {} newest {}", list.len(), list[0].app);
    assert_eq!(o.get(&list[0].id).await?, backup("0.1.5"));
    o.delete(&list[0].id).await?;
    assert_eq!(o.get(&list[0].id).await, Err(Error::Other("That backup isn't there any more.".into())));
    assert!(matches!(o.add(backup("x").replace("false", "true")).await, Err(Error::Other(_))), "never with viewers");

    let next = refresh(&at, &tokens.refresh).await?;
    assert_eq!(who(&at, &next.access).await?, person);
    println!("renewed");
    if std::env::var_os("STAY").is_some() {
        println!("waiting for the end");
        while (Online { at: &at, access: &next.access }).list().await.is_ok() {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        }
        assert_eq!(refresh(&at, &next.refresh).await.err(), Some(Error::SignedOut));
        println!("ended there, and so here");
        return Ok(());
    }
    let o = Online { at: &at, access: &next.access };
    o.delete_all().await?;
    println!("left {}", o.list().await?.len());
    sign_out(&at, &next.refresh).await?;
    assert_eq!(refresh(&at, &next.refresh).await.err(), Some(Error::SignedOut));
    println!("signed out");
    Ok(())
}
