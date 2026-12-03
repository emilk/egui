use ahash::HashMap;
use alloc::sync::Arc;
use core::task::Poll;
use egui::{
    load::{Bytes, BytesLoadResult, BytesLoader, BytesPoll, LoadError},
    mutex::Mutex,
};

/// A file downloaded by a [`HttpFetcher`].
#[derive(Clone)]
pub struct HttpFile {
    /// The contents of the file.
    pub bytes: Arc<[u8]>,

    /// The value of the `Content-Type` header, if any.
    pub mime: Option<String>,
}

/// Called by a [`HttpFetcher`] when a download finishes, with either the file or an error message.
pub type HttpFetchCallback = Box<dyn FnOnce(Result<HttpFile, String>) + Send>;

/// Downloads files over `http://` and `https://` for a [`HttpLoader`].
///
/// Implement this to use your own HTTP client with [`HttpLoader`].
/// With the `ehttp` feature, you can use `EhttpHttpFetcher`.
pub trait HttpFetcher: Send + Sync {
    /// Start a GET request for `uri`, and call `on_done` when it finishes.
    ///
    /// This must not block. `on_done` may be called from any thread.
    /// Responses with a non-success status code should be reported as errors.
    fn fetch(&self, uri: &str, on_done: HttpFetchCallback);
}

type Entry = Poll<Result<HttpFile, String>>;

const PROTOCOLS: &[&str] = &["http://", "https://"];

/// A [`BytesLoader`] for `http://` and `https://` URIs.
///
/// The actual downloading is done by a [`HttpFetcher`].
///
/// To use your own [`HttpFetcher`], install this loader before calling
/// [`crate::install_image_loaders`]:
///
/// ```ignore
/// ctx.add_bytes_loader(Arc::new(HttpLoader::new(MyFetcher)));
/// egui_extras::install_image_loaders(&ctx);
/// ```
pub struct HttpLoader {
    fetcher: Box<dyn HttpFetcher>,
    cache: Arc<Mutex<HashMap<String, Entry>>>,
}

impl HttpLoader {
    /// The loader id of [`HttpLoader`].
    pub const ID: &'static str = egui::generate_loader_id!(HttpLoader);

    /// Create a loader that downloads files with the given [`HttpFetcher`].
    pub fn new(fetcher: impl HttpFetcher + 'static) -> Self {
        Self {
            fetcher: Box::new(fetcher),
            cache: Default::default(),
        }
    }
}

fn starts_with_one_of(s: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|prefix| s.starts_with(prefix))
}

impl BytesLoader for HttpLoader {
    fn id(&self) -> &str {
        Self::ID
    }

    fn load(&self, ctx: &egui::Context, uri: &str) -> BytesLoadResult {
        if !starts_with_one_of(uri, PROTOCOLS) {
            return Err(LoadError::NotSupported);
        }

        let mut cache = self.cache.lock();
        if let Some(entry) = cache.get(uri).cloned() {
            match entry {
                Poll::Ready(Ok(file)) => Ok(BytesPoll::Ready {
                    size: None,
                    bytes: Bytes::Shared(file.bytes),
                    mime: file.mime,
                }),
                Poll::Ready(Err(err)) => Err(LoadError::Loading(err)),
                Poll::Pending => Ok(BytesPoll::Pending { size: None }),
            }
        } else {
            log::trace!("started loading {uri:?}");

            let uri = uri.to_owned();
            cache.insert(uri.clone(), Poll::Pending);
            drop(cache);

            let on_done: HttpFetchCallback = {
                let ctx = ctx.clone();
                let cache = Arc::clone(&self.cache);
                let uri = uri.clone();
                Box::new(move |result| {
                    let repaint = {
                        let mut cache = cache.lock();
                        if let std::collections::hash_map::Entry::Occupied(mut entry) =
                            cache.entry(uri.clone())
                        {
                            let entry = entry.get_mut();
                            *entry = Poll::Ready(result);
                            log::trace!("Finished loading {uri:?}");
                            true
                        } else {
                            log::trace!(
                                "Canceled loading {uri:?}\nNote: This can happen if `forget_image` is called while the image is still loading."
                            );
                            false
                        }
                    };
                    // We may not lock Context while the cache lock is held (see ImageLoader::load
                    // for details).
                    if repaint {
                        ctx.request_repaint();
                    }
                })
            };
            self.fetcher.fetch(&uri, on_done);

            Ok(BytesPoll::Pending { size: None })
        }
    }

    fn forget(&self, uri: &str) {
        let _ = self.cache.lock().remove(uri);
    }

    fn forget_all(&self) {
        self.cache.lock().clear();
    }

    fn byte_size(&self) -> usize {
        self.cache
            .lock()
            .values()
            .map(|entry| match entry {
                Poll::Ready(Ok(file)) => {
                    file.bytes.len() + file.mime.as_ref().map_or(0, |m| m.len())
                }
                Poll::Ready(Err(err)) => err.len(),
                _ => 0,
            })
            .sum()
    }

    fn has_pending(&self) -> bool {
        self.cache.lock().values().any(|entry| entry.is_pending())
    }
}

/// A [`HttpFetcher`] using [`ehttp`], with [`ring`](https://docs.rs/ring) for TLS.
#[cfg(feature = "ehttp")]
#[derive(Default)]
pub struct EhttpHttpFetcher {
    request_template: Option<Box<dyn Fn(ehttp::Request) -> ehttp::Request + Send + Sync>>,
}

#[cfg(feature = "ehttp")]
impl EhttpHttpFetcher {
    /// Provide a request template to modify requests before they're sent,
    /// e.g. to add headers.
    pub fn with_request_template<
        F: Fn(ehttp::Request) -> ehttp::Request + Send + Sync + 'static,
    >(
        mut self,
        request_template: F,
    ) -> Self {
        self.request_template = Some(Box::new(request_template));
        self
    }
}

#[cfg(feature = "ehttp")]
impl HttpFetcher for EhttpHttpFetcher {
    fn fetch(&self, uri: &str, on_done: HttpFetchCallback) {
        let request = ehttp::Request::get(uri);
        let request = match &self.request_template {
            Some(template) => template(request),
            None => request,
        };

        let uri = uri.to_owned();
        ehttp::fetch(request, move |response| {
            let result = match response {
                Ok(response) => file_from_ehttp_response(&uri, response),
                Err(err) => {
                    // Log details; return summary
                    log::error!("Failed to load {uri:?}: {err}");
                    Err(format!("Failed to load {uri:?}"))
                }
            };
            on_done(result);
        });
    }
}

#[cfg(feature = "ehttp")]
fn file_from_ehttp_response(uri: &str, response: ehttp::Response) -> Result<HttpFile, String> {
    if !response.ok {
        let ehttp::Response {
            status,
            status_text,
            ..
        } = &response;
        return Err(match response.text() {
            Some(response_text) => {
                format!("failed to load {uri:?}: {status} {status_text} {response_text}")
            }
            None => format!("failed to load {uri:?}: {status} {status_text}"),
        });
    }

    let mime = response.content_type().map(|v| v.to_owned());
    let bytes = response.bytes.into();

    Ok(HttpFile { bytes, mime })
}
