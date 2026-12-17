fn main() -> Result<(), String> {
    // Sign-in registers this executable for crabme:// links while it runs,
    // so the browser's hand-off arrives as a second copy of this check.
    if let Some(link) = std::env::args().nth(1)
        && link.starts_with(groupme_service::CALLBACK)
    {
        groupme_service::forward(&link);
        return Ok(());
    }
    println!(
        "CrabMe is an independent client powered by GroupMe®. GroupMe did not build or endorse it."
    );
    println!("Review https://groupme.com/terms and the repository's TERMS.md and PRIVACY.md.");
    println!(
        "Type AGREE to accept the GroupMe and CrabMe terms and acknowledge the privacy policy."
    );
    let mut input = String::new();
    std::io::stdin()
        .read_line(&mut input)
        .map_err(|e| e.to_string())?;
    if input.trim() != "AGREE" {
        return Err("Sign-in cancelled".into());
    }
    let runtime = tokio::runtime::Runtime::new().map_err(|_| "Runtime unavailable")?;
    let received = runtime.block_on(async {
        let (service, received) = groupme_service::sign_in_once().await?;
        service.profile().await?;
        Ok::<_, String>(received)
    })?;
    println!("OAuth succeeded. GroupMe accepted the token at GET /v3/users/me.");
    // Shapes only: never the token, code, state or callback URL.
    println!(
        "Callback: {}; state {}.",
        if received.code {
            "authorization code, exchanged with PKCE"
        } else {
            "access token returned directly"
        },
        if received.state {
            "returned and matched"
        } else {
            "not returned"
        }
    );
    Ok(())
}
