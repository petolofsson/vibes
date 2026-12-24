use super::{Client, Error, PAGE_SIZE, RequestBuilder, TrackId, YOUTUBE, form};
use reqwest::header::CONTENT_TYPE;
use serde::Deserialize;
use serde_json::json;
use vibes::{app::Comment, clean};

#[derive(Clone)]
pub(in crate::youtube) struct Post {
    pub id: String,
    pub message: Comment,
}

pub(super) enum Operation<'a> {
    List(&'a TrackId),
    Replies(&'a str, Option<&'a str>),
    Reply(&'a str, &'a str),
    Channel,
    Post(&'a TrackId, &'a str),
}

impl Operation<'_> {
    pub(super) fn build(&self, client: &Client) -> RequestBuilder {
        let url = format!("https://{YOUTUBE}/youtube/v3/commentThreads");
        match self {
            Self::List(id) => client.get(format!(
                "{url}?{}",
                form(&[
                    ("part", "snippet"),
                    ("videoId", id.as_str()),
                    ("textFormat", "plainText"),
                    ("order", "relevance"),
                    ("maxResults", "50"),
                    (
                        "fields",
                        "items(snippet(totalReplyCount,topLevelComment(id,snippet(authorDisplayName,textDisplay))))"
                    ),
                ])
            )),
            Self::Replies(parent, page) => {
                let mut args = vec![
                    ("part", "snippet"),
                    ("parentId", *parent),
                    ("textFormat", "plainText"),
                    ("maxResults", "50"),
                    ("fields", "nextPageToken,items(id,snippet(authorDisplayName,textDisplay))"),
                ];
                if let Some(token) = page {
                    args.push(("pageToken", *token));
                }
                client.get(format!("https://{YOUTUBE}/youtube/v3/comments?{}", form(&args)))
            }
            Self::Reply(parent, text) => client
                .post(format!("https://{YOUTUBE}/youtube/v3/comments?part=snippet&fields=id"))
                .header(CONTENT_TYPE, "application/json")
                .body(json!({"snippet":{"parentId":parent,"textOriginal":text}}).to_string()),
            Self::Channel => client.get(format!(
                "https://{YOUTUBE}/youtube/v3/channels?{}",
                form(&[
                    ("part", "snippet"),
                    ("mine", "true"),
                    ("fields", "items(snippet(title))")
                ])
            )),
            Self::Post(id, text) => client
                .post(format!("{url}?part=snippet&fields=id"))
                .header(CONTENT_TYPE, "application/json")
                .body(
                    json!({"snippet":{"videoId":id.as_str(),
                    "topLevelComment":{"snippet":{"textOriginal":text}}}})
                    .to_string(),
                ),
        }
    }
}

#[derive(Deserialize)]
struct Items<T> {
    items: Vec<WithSnippet<T>>,
}

#[derive(Deserialize)]
struct WithSnippet<T> {
    snippet: T,
}

#[derive(Deserialize)]
struct Message {
    id: String,
    snippet: Text,
}

#[derive(Deserialize)]
struct Text {
    #[serde(rename = "authorDisplayName", default)]
    author: String,
    #[serde(rename = "textDisplay")]
    text: String,
}

impl Message {
    fn post(self, replies: usize) -> Result<Post, Error> {
        if self.id.is_empty()
            || self.id.len() > 256
            || !self
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        {
            return Err(Error::Response);
        }
        let author = clean(&self.snippet.author);
        let text = vibes::clean_comment(&self.snippet.text);
        Ok(Post {
            id: self.id,
            message: Comment {
                author: if author.trim().is_empty() {
                    "Unknown".into()
                } else {
                    author
                },
                text,
                replies,
            },
        })
    }
}

pub(super) fn list(data: &[u8]) -> Result<Vec<Post>, Error> {
    #[derive(Deserialize)]
    struct Thread {
        #[serde(rename = "topLevelComment")]
        top: Message,
        #[serde(rename = "totalReplyCount", default)]
        replies: usize,
    }
    let body: Items<Thread> = serde_json::from_slice(data).map_err(|_| Error::Response)?;
    if body.items.len() > PAGE_SIZE {
        return Err(Error::Response);
    }
    body.items
        .into_iter()
        .map(|row| row.snippet.top.post(row.snippet.replies))
        .collect()
}

pub(super) fn replies(data: &[u8]) -> Result<(Vec<Post>, Option<String>), Error> {
    #[derive(Deserialize)]
    struct Page {
        items: Vec<Message>,
        #[serde(rename = "nextPageToken")]
        next: Option<String>,
    }
    let page: Page = serde_json::from_slice(data).map_err(|_| Error::Response)?;
    if page.items.len() > PAGE_SIZE
        || page
            .next
            .as_ref()
            .is_some_and(|t| t.len() > 1024 || t.is_empty())
    {
        return Err(Error::Response);
    }
    Ok((
        page.items
            .into_iter()
            .map(|msg| msg.post(0))
            .collect::<Result<_, _>>()?,
        page.next,
    ))
}

pub(super) fn channel(data: &[u8]) -> Result<String, Error> {
    #[derive(Deserialize)]
    struct Channel {
        title: String,
    }
    let body: Items<Channel> = serde_json::from_slice(data).map_err(|_| Error::Response)?;
    let [channel] = body.items.as_slice() else {
        return Err(Error::Forbidden);
    };
    let title = clean(&channel.snippet.title);
    if title.trim().is_empty() {
        return Err(Error::Response);
    }
    Ok(title)
}

pub(super) fn disabled(data: &[u8]) -> bool {
    #[derive(Deserialize)]
    struct Failure {
        error: Reasons,
    }
    #[derive(Deserialize)]
    struct Reasons {
        errors: Vec<Reason>,
    }
    #[derive(Deserialize)]
    struct Reason {
        reason: String,
    }
    serde_json::from_slice::<Failure>(data).is_ok_and(|f| {
        f.error
            .errors
            .iter()
            .any(|r| r.reason == "commentsDisabled")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_and_channel_are_untrusted() {
        let thread = json!({"snippet":{"topLevelComment":{"id":"abc","snippet":{"authorDisplayName":"@x\u{1b}[0m", "textDisplay":"One\r\n海\u{1b}]52;c;PRIVATE\u{7}"}}}});
        assert_eq!(
            list(json!({"items":[thread]}).to_string().as_bytes()).unwrap()[0].message,
            Comment {
                author: "@x".into(),
                text: "One 海".into(),
                replies: 0
            }
        );
        assert!(list(json!({"items":vec![thread;51]}).to_string().as_bytes()).is_err());
        assert!(channel(br#"{"items":[]}"#).is_err());
        assert_eq!(
            channel(br#"{"items":[{"snippet":{"title":"My channel"}}]}"#).unwrap(),
            "My channel"
        );
        assert!(disabled(
            br#"{"error":{"errors":[{"reason":"commentsDisabled"}]}}"#
        ));
        assert!(!disabled(
            br#"{"error":{"errors":[{"reason":"quotaExceeded"}]}}"#
        ));
    }

    #[test]
    fn replies_preserve_long_text_and_reject_invalid_ids() {
        let body = "海 and sun ".repeat(100);
        let mut data = json!({"nextPageToken":"next","items":[{"id":"abc.123","snippet":{"authorDisplayName":"@x","textDisplay":body}}]});
        let (posts, next) = replies(data.to_string().as_bytes()).unwrap();
        assert_eq!(next.as_deref(), Some("next"));
        assert_eq!(posts[0].message.text, body.trim());
        data["items"][0]["id"] = json!("abc&private");
        assert!(replies(data.to_string().as_bytes()).is_err());
    }

    #[tokio::test]
    async fn comment_content_never_enters_a_url() {
        let client = super::super::https().unwrap().build().unwrap();
        let id = TrackId::parse("aZ03x-_9876".into()).unwrap();
        let list = Operation::List(&id).build(&client).build().unwrap();
        assert_eq!(list.method(), reqwest::Method::GET);
        assert!(list.url().as_str().contains("videoId=aZ03x-_9876"));
        let post = Operation::Post(&id, "PRIVATE & 海")
            .build(&client)
            .build()
            .unwrap();
        assert_eq!(post.method(), reqwest::Method::POST);
        assert!(!post.url().as_str().contains("PRIVATE"));
        let data: serde_json::Value =
            serde_json::from_slice(post.body().unwrap().as_bytes().unwrap()).unwrap();
        assert_eq!(
            data["snippet"]["topLevelComment"]["snippet"]["textOriginal"],
            "PRIVATE & 海"
        );
        assert_eq!(data["snippet"]["videoId"], "aZ03x-_9876");
        let reply = Operation::Reply("abc.123", "PRIVATE & 海")
            .build(&client)
            .build()
            .unwrap();
        assert_eq!(reply.method(), reqwest::Method::POST);
        assert_eq!(reply.url().path(), "/youtube/v3/comments");
        assert!(!reply.url().as_str().contains("PRIVATE"));
        let data: serde_json::Value =
            serde_json::from_slice(reply.body().unwrap().as_bytes().unwrap()).unwrap();
        assert_eq!(
            data,
            json!({"snippet":{"parentId":"abc.123","textOriginal":"PRIVATE & 海"}})
        );
    }
}
