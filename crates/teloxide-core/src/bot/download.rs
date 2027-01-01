#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
use std::path::Path;

use bytes::Bytes;
use futures::StreamExt;

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
use tokio::io::{AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::{
    bot::Bot,
    net::{self, Destination, Download},
    send::{MaybeSendBoxFuture, MaybeSendBoxStream},
    DownloadError,
};

impl Download for Bot {
    type Err<'dst> = DownloadError;

    // I would like to unbox this, but my coworkers will kill me if they'll see yet
    // another hand written `Future`. (waffle)
    type Fut<'dst> = MaybeSendBoxFuture<'dst, Result<(), Self::Err<'dst>>>;

    fn download_file<'dst>(
        &self,
        path: &'dst str,
        destination: &'dst mut Destination<'dst>,
    ) -> Self::Fut<'dst> {
        // The local bot API server fast-path needs a filesystem, which wasm32
        // does not have.
        #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
        {
            let is_localhost = match &self.api_url.host_str() {
                Some(host) => ["localhost", "127.0.0.1", "::1"].contains(host),
                None => false,
            };
            // If path is absolute and api_url contains localhost, it is pretty clear there
            // is a local TBA server with --local option, we can just copy the file
            if is_localhost && Path::new(&path).is_absolute() {
                return Box::pin(copy_file(path, destination));
            }
        }

        Box::pin(net::download_file(
            &self.client,
            reqwest::Url::clone(&*self.api_url),
            &self.token,
            path,
            destination,
        ))
    }

    type StreamErr = reqwest::Error;

    type Stream = MaybeSendBoxStream<'static, Result<Bytes, Self::StreamErr>>;

    fn download_file_stream(&self, path: &str) -> Self::Stream {
        Box::pin(
            net::download_file_stream(
                &self.client,
                reqwest::Url::clone(&*self.api_url),
                &self.token,
                path,
            )
            .map(|res| res.map_err(crate::errors::hide_token)),
        )
    }
}

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
async fn copy_file<'o, D>(path: &'o str, dst: &'o mut D) -> Result<(), DownloadError>
where
    D: ?Sized + AsyncWrite + Unpin,
{
    let mut src_file = tokio::fs::File::open(path).await?;

    let mut buffer = [0; 128 * 1024];
    loop {
        let n = src_file.read(&mut buffer).await?;
        if n == 0 {
            break;
        }

        dst.write_all(&buffer[..n]).await?;
    }

    dst.flush().await?;
    Ok(())
}
