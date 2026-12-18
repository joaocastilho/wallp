use crate::config::{Orientation, SortBy};
use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::Path;
use tokio::io::AsyncWriteExt;

#[derive(Debug, Clone, Deserialize)]
pub struct UnsplashPhoto {
    pub id: String,
    #[serde(default)]
    pub slug: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub alt_description: Option<String>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub likes: Option<u32>,
    pub urls: UnsplashUrls,
    pub user: UnsplashUser,
    pub links: UnsplashLinks,
}

impl UnsplashPhoto {
    /// Returns an optimized download URL using Imgix sizing parameters on `urls.raw`
    /// when available, falling back to `urls.full`.
    #[must_use]
    pub fn download_url(&self) -> String {
        if let Some(raw) = &self.urls.raw
            && !raw.is_empty()
        {
            let sep = if raw.contains('?') { '&' } else { '?' };
            return format!("{raw}{sep}w=3840&q=85&fm=jpg&fit=max");
        }
        self.urls.full.clone()
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct UnsplashUrls {
    pub full: String,
    #[serde(default)]
    pub raw: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UnsplashUser {
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UnsplashLinks {
    pub html: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UnsplashSearchResponse {
    #[serde(default)]
    pub total: u32,
    #[serde(default)]
    pub total_pages: u32,
    pub results: Vec<UnsplashPhoto>,
}

pub struct UnsplashClient {
    client: reqwest::Client,
    access_key: String,
}

impl UnsplashClient {
    #[must_use]
    #[allow(clippy::missing_panics_doc)]
    pub fn new(access_key: &str) -> Self {
        let client = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(10))
            .timeout(std::time::Duration::from_secs(30))
            .user_agent(concat!("wallp/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("Failed to build HTTP client");
        Self {
            client,
            access_key: access_key.trim().to_string(),
        }
    }

    /// Fetch a batch of random photos from Unsplash using either a search query
    /// or a list of collection IDs, filtered by `orientation`.
    ///
    /// # Errors
    ///
    /// Returns an error if the network request fails, if the response is not valid JSON,
    /// or if the API returns an error status code.
    pub async fn fetch_random_batch(
        &self,
        collections: &[String],
        query: Option<&str>,
        orientation: Orientation,
        count: usize,
    ) -> Result<Vec<UnsplashPhoto>> {
        let url = "https://api.unsplash.com/photos/random";
        let clamped_count = count.clamp(1, 30).to_string();
        let collection_str = collections.join(",");

        let mut params: Vec<(&str, &str)> = vec![("count", clamped_count.as_str())];
        if let Some(ori) = orientation.as_api_param() {
            params.push(("orientation", ori));
        }

        if let Some(q) = query
            && !q.trim().is_empty()
        {
            params.push(("query", q.trim()));
        } else if !collection_str.is_empty() {
            params.push(("collections", collection_str.as_str()));
        }

        let response = self
            .client
            .get(url)
            .header("Authorization", format!("Client-ID {}", self.access_key))
            .query(&params)
            .send()
            .await
            .context("Failed to send Unsplash request")?;

        let status = response.status();
        if !status.is_success() {
            let text = response.text().await.unwrap_or_default();
            anyhow::bail!("Unsplash API Error {status}: {text}");
        }

        let photos: Vec<UnsplashPhoto> = response
            .json()
            .await
            .context("Failed to parse Unsplash response")?;

        if photos.is_empty() {
            anyhow::bail!("No photos returned");
        }

        Ok(photos)
    }

    /// Search photos on Unsplash using `/search/photos` with query, orientation, and sort order.
    ///
    /// # Errors
    ///
    /// Returns an error if the query is empty, the network request fails, the API returns an error
    /// status code, or the response cannot be parsed.
    pub async fn search_photos(
        &self,
        query: &str,
        orientation: Orientation,
        sort_by: SortBy,
        page: u32,
        per_page: usize,
    ) -> Result<UnsplashSearchResponse> {
        let trimmed_query = query.trim();
        if trimmed_query.is_empty() {
            anyhow::bail!("Search query cannot be empty");
        }

        let url = "https://api.unsplash.com/search/photos";
        let page_str = page.max(1).to_string();
        let per_page_str = per_page.clamp(1, 30).to_string();

        let mut params: Vec<(&str, &str)> = vec![
            ("query", trimmed_query),
            ("page", page_str.as_str()),
            ("per_page", per_page_str.as_str()),
            ("order_by", sort_by.as_api_param()),
        ];

        if let Some(ori) = orientation.as_api_param() {
            params.push(("orientation", ori));
        }

        let response = self
            .client
            .get(url)
            .header("Authorization", format!("Client-ID {}", self.access_key))
            .query(&params)
            .send()
            .await
            .context("Failed to send Unsplash search request")?;

        let status = response.status();
        if !status.is_success() {
            let text = response.text().await.unwrap_or_default();
            anyhow::bail!("Unsplash Search API Error {status}: {text}");
        }

        let search_resp: UnsplashSearchResponse = response
            .json()
            .await
            .context("Failed to parse Unsplash search response")?;

        if search_resp.results.is_empty() {
            anyhow::bail!("No photos returned for search query '{trimmed_query}'");
        }

        Ok(search_resp)
    }

    ///
    /// # Errors
    ///
    /// Returns an error if the network request fails, if the response is not a valid JSON or missing elements,
    /// or if the API returns an error status code.
    #[allow(dead_code)]
    pub async fn fetch_random(&self, collections: &[String]) -> Result<UnsplashPhoto> {
        let photos = self
            .fetch_random_batch(collections, None, Orientation::Landscape, 1)
            .await?;
        photos.into_iter().next().context("No photos returned")
    }

    ///
    /// # Errors
    ///
    /// Returns an error if the image fails to download or fails to save to the filesystem.
    pub async fn download_image(&self, url: &str, path: &Path) -> Result<()> {
        let response = self
            .client
            .get(url)
            .send()
            .await
            .context("Failed to download image")?;

        if !response.status().is_success() {
            anyhow::bail!("Failed to download image: status {}", response.status());
        }

        let bytes = response
            .bytes()
            .await
            .context("Failed to get image bytes")?;

        if bytes.len() < 1024 {
            anyhow::bail!(
                "Downloaded file too small ({} bytes), likely invalid",
                bytes.len()
            );
        }

        // Ensure directory exists
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .context("Failed to create wallpaper directory")?;
        }

        // Write to a sibling temporary file first so partial writes never leave corrupt images
        let tmp_path = path.with_extension(format!("jpg.tmp.{}", std::process::id()));
        let write_result = async {
            let mut file = tokio::fs::File::create(&tmp_path)
                .await
                .context("Failed to create temporary image file")?;
            file.write_all(&bytes)
                .await
                .context("Failed to write image to file")?;
            file.flush().await.context("Failed to flush image file")?;
            Ok::<(), anyhow::Error>(())
        }
        .await;

        if let Err(e) = write_result {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(e);
        }

        if let Err(e) = tokio::fs::rename(&tmp_path, path).await {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(e).context("Failed to move downloaded image into place");
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_unsplash_client_new() {
        let client = UnsplashClient::new("test_key");
        assert_eq!(client.access_key, "test_key");
    }

    #[test]
    fn test_unsplash_client_new_trims_whitespace() {
        let client = UnsplashClient::new("  test_key  ");
        assert_eq!(client.access_key, "test_key");
    }

    #[test]
    fn test_unsplash_photo_deserialization() -> anyhow::Result<()> {
        let json = r#"{
            "id": "abc123",
            "description": "A beautiful sunset",
            "alt_description": "Sunset over mountains",
            "urls": {
                "full": "https://example.com/full.jpg"
            },
            "user": {
                "name": "John Doe"
            },
            "links": {
                "html": "https://unsplash.com/photos/abc123"
            }
        }"#;

        let photo: UnsplashPhoto = serde_json::from_str(json)?;
        assert_eq!(photo.id, "abc123");
        assert_eq!(photo.description, Some("A beautiful sunset".to_string()));
        assert_eq!(
            photo.alt_description,
            Some("Sunset over mountains".to_string())
        );
        assert_eq!(photo.urls.full, "https://example.com/full.jpg");
        assert_eq!(photo.user.name, "John Doe");
        assert_eq!(photo.links.html, "https://unsplash.com/photos/abc123");
        Ok(())
    }

    #[test]
    fn test_unsplash_photo_optional_fields() -> anyhow::Result<()> {
        let json = r#"{
            "id": "abc123",
            "urls": {
                "full": "https://example.com/full.jpg"
            },
            "user": {
                "name": "John Doe"
            },
            "links": {
                "html": "https://unsplash.com/photos/abc123"
            }
        }"#;

        let photo: UnsplashPhoto = serde_json::from_str(json)?;
        assert_eq!(photo.id, "abc123");
        assert_eq!(photo.description, None);
        assert_eq!(photo.alt_description, None);
        assert_eq!(photo.download_url(), "https://example.com/full.jpg");
        Ok(())
    }

    #[test]
    fn test_unsplash_photo_download_url_uses_raw_with_imgix() -> anyhow::Result<()> {
        let json = r##"{
            "id": "raw123",
            "slug": "snowy-peaks-raw123",
            "width": 5472,
            "height": 3648,
            "color": "#1a2b3c",
            "likes": 420,
            "urls": {
                "full": "https://example.com/full.jpg",
                "raw": "https://images.unsplash.com/photo-123?ixid=abc"
            },
            "user": { "name": "Jane" },
            "links": { "html": "https://unsplash.com/photos/raw123" }
        }"##;

        let photo: UnsplashPhoto = serde_json::from_str(json)?;
        assert_eq!(photo.width, Some(5472));
        assert_eq!(photo.height, Some(3648));
        assert_eq!(photo.color.as_deref(), Some("#1a2b3c"));
        assert_eq!(photo.likes, Some(420));
        assert_eq!(
            photo.download_url(),
            "https://images.unsplash.com/photo-123?ixid=abc&w=3840&q=85&fm=jpg&fit=max"
        );
        Ok(())
    }

    #[test]
    fn test_unsplash_search_response_deserialization() -> anyhow::Result<()> {
        let json = r##"{
            "total": 42,
            "total_pages": 2,
            "results": [
                {
                    "id": "oled1",
                    "description": "Deep black OLED abstract",
                    "width": 3840,
                    "height": 2160,
                    "color": "#050505",
                    "likes": 150,
                    "urls": {
                        "full": "https://example.com/oled1_full.jpg",
                        "raw": "https://images.unsplash.com/oled1"
                    },
                    "user": { "name": "Artist" },
                    "links": { "html": "https://unsplash.com/photos/oled1" }
                }
            ]
        }"##;

        let resp: UnsplashSearchResponse = serde_json::from_str(json)?;
        assert_eq!(resp.total, 42);
        assert_eq!(resp.total_pages, 2);
        assert_eq!(resp.results.len(), 1);
        assert_eq!(resp.results[0].id, "oled1");
        Ok(())
    }
}
