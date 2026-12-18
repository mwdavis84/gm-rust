use super::*;
#[derive(serde::Deserialize)]
struct Block {
    user_id: String,
    blocked_user_id: String,
}
#[derive(serde::Deserialize)]
struct List {
    blocks: Vec<Block>,
}
#[derive(serde::Deserialize)]
struct Between {
    between: bool,
}
impl Session {
    pub(crate) async fn blocks(&self) -> Result<Vec<String>, String> {
        let me = self.fetch_profile().await?.id;
        numeric(&me)?;
        let list = self
            .get::<List>(&format!("blocks?user={me}"))
            .await?
            .ok_or("No block list returned")?;
        let mut contacts = vec![];
        for row in list.blocks {
            if row.user_id != me || row.blocked_user_id == me {
                return Err("Unexpected block list".into());
            }
            numeric(&row.blocked_user_id)?;
            contacts.push(row.blocked_user_id);
        }
        Ok(contacts)
    }
    async fn block_query(&self, other: &str) -> Result<String, String> {
        numeric(other)?;
        let me = self.fetch_profile().await?.id;
        numeric(&me)?;
        if other == me {
            return Err("Choose another person.".into());
        }
        Ok(format!("user={me}&otherUser={other}"))
    }
    pub(crate) async fn between(&self, other: &str) -> Result<bool, String> {
        let query = self.block_query(other).await?;
        self.get::<Between>(&format!("blocks/between?{query}"))
            .await?
            .map(|v| v.between)
            .ok_or_else(|| "No block status returned".into())
    }
    pub(crate) async fn change_block(&self, other: &str, blocked: bool) -> Result<(), String> {
        let query = self.block_query(other).await?;
        let url = format!("{}/blocks?{query}", self.base);
        let request = if blocked {
            self.http.post(url)
        } else {
            self.http.delete(url)
        };
        let response = request
            .header("X-Access-Token", self.token.clone())
            .authed(self)
            .await
            .map_err(|_| "Could not confirm the change. Check the block list.")?;
        if !response.status().is_success() {
            return Err("GroupMe declined the change. Check the block list.".into());
        }
        if self.blocks().await?.iter().any(|id| id == other) != blocked {
            return Err("Could not verify the change. Check the block list.".into());
        }
        Ok(())
    }
}
