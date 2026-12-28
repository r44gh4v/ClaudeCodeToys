//! Keeps the app from reaching another computer because a file told it to.
//!
//! On Windows, asking whether `\\server\share\file` exists connects to the
//! server and signs in to it with the user's account. Project files, plugin
//! records and the like can name such a path, and a link can lead to one. Every
//! service reads through [`GuardedFs`], which refuses both before anything is
//! touched, unless the place is the configuration folder, the home folder or a
//! registered project that is itself on that share. The `\\wsl.localhost`
//! paths the app builds for a distribution are made by the file adapter below
//! this and are not affected.

use std::sync::Arc;

use async_trait::async_trait;
use cct_contracts::dto::EnvironmentInfo;
use cct_domain::pathutil::{is_network, is_within, join, normalize};

use crate::ports::{DirEntry, EnvFs, FileStat, PortError, PortResult, ProjectRepo};

pub struct GuardedFs {
    inner: Arc<dyn EnvFs>,
    projects: Arc<dyn ProjectRepo>,
}

impl GuardedFs {
    pub fn new(inner: Arc<dyn EnvFs>, projects: Arc<dyn ProjectRepo>) -> Self {
        Self { inner, projects }
    }

    /// Whether a path on another computer is one the user put there: inside
    /// the configuration folder, the home folder or a registered project.
    async fn belongs(&self, env: &EnvironmentInfo, path: &str) -> PortResult<bool> {
        let style = env.path_style;
        let mut roots: Vec<String> = [&env.config_dir, &env.home].into_iter().filter(|root| !root.is_empty()).cloned().collect();
        roots.extend(self.projects.list(Some(&env.id)).await?.into_iter().map(|project| project.path));
        for root in &roots {
            if is_network(style, root) && is_within(style, path, root) {
                return Ok(true);
            }
        }
        // A mapped drive or a linked folder of the user's own is on a share too.
        for root in &roots {
            if let Ok(real) = self.inner.resolve(env, root).await
                && is_network(style, &real)
                && is_within(style, path, &real)
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    async fn check(&self, env: &EnvironmentInfo, path: &str) -> PortResult<()> {
        let style = env.path_style;
        if style != cct_domain::pathutil::PathStyle::Windows {
            return Ok(());
        }
        let refused = || PortError::Elsewhere(path.to_owned());
        if is_network(style, path) || is_network(style, &normalize(style, path)) {
            return if self.belongs(env, path).await? { Ok(()) } else { Err(refused()) };
        }
        // Where the whole path goes, not only the link: a link above a
        // project leads to a parent of it.
        let Some((link, destination)) = self.inner.network_link(env, path).await? else { return Ok(()) };
        // A link the user made in their configuration folder is their own
        // choice. Plugins are downloaded, so theirs are not.
        let own =
            !env.config_dir.is_empty() && is_within(style, &link, &env.config_dir) && !is_within(style, &link, &join(style, &env.config_dir, &["plugins"]));
        if own || self.belongs(env, &normalize(style, &destination)).await? { Ok(()) } else { Err(refused()) }
    }
}

#[async_trait]
impl EnvFs for GuardedFs {
    async fn read(&self, env: &EnvironmentInfo, path: &str) -> PortResult<Option<Vec<u8>>> {
        self.check(env, path).await?;
        self.inner.read(env, path).await
    }

    async fn read_ends(&self, env: &EnvironmentInfo, path: &str, head: usize, tail: usize) -> PortResult<(Vec<u8>, Vec<u8>)> {
        self.check(env, path).await?;
        self.inner.read_ends(env, path, head, tail).await
    }

    async fn write_atomic(&self, env: &EnvironmentInfo, path: &str, content: &[u8]) -> PortResult<()> {
        self.check(env, path).await?;
        self.inner.write_atomic(env, path, content).await
    }

    async fn write_if_unchanged(&self, env: &EnvironmentInfo, path: &str, expected: Option<&[u8]>, content: &[u8], mode: Option<u32>) -> PortResult<()> {
        self.check(env, path).await?;
        self.inner.write_if_unchanged(env, path, expected, content, mode).await
    }

    async fn remove_if_unchanged(&self, env: &EnvironmentInfo, path: &str, expected: &[u8]) -> PortResult<()> {
        self.check(env, path).await?;
        self.inner.remove_if_unchanged(env, path, expected).await
    }

    async fn mode(&self, env: &EnvironmentInfo, path: &str) -> PortResult<Option<u32>> {
        self.check(env, path).await?;
        self.inner.mode(env, path).await
    }

    async fn modes(&self, env: &EnvironmentInfo, paths: &[String]) -> PortResult<Vec<Option<u32>>> {
        for path in paths {
            self.check(env, path).await?;
        }
        // Passed on whole: below this, several files are one question.
        self.inner.modes(env, paths).await
    }

    async fn remove_file(&self, env: &EnvironmentInfo, path: &str) -> PortResult<()> {
        self.check(env, path).await?;
        self.inner.remove_file(env, path).await
    }

    async fn remove_dir_all(&self, env: &EnvironmentInfo, path: &str) -> PortResult<()> {
        self.check(env, path).await?;
        self.inner.remove_dir_all(env, path).await
    }

    async fn remove_dir_if_empty(&self, env: &EnvironmentInfo, path: &str) -> PortResult<bool> {
        self.check(env, path).await?;
        self.inner.remove_dir_if_empty(env, path).await
    }

    async fn list(&self, env: &EnvironmentInfo, dir: &str) -> PortResult<Vec<DirEntry>> {
        self.check(env, dir).await?;
        self.inner.list(env, dir).await
    }

    async fn stat(&self, env: &EnvironmentInfo, path: &str) -> PortResult<FileStat> {
        self.check(env, path).await?;
        self.inner.stat(env, path).await
    }

    async fn resolve(&self, env: &EnvironmentInfo, path: &str) -> PortResult<String> {
        self.check(env, path).await?;
        self.inner.resolve(env, path).await
    }

    async fn network_link(&self, env: &EnvironmentInfo, path: &str) -> PortResult<Option<(String, String)>> {
        self.inner.network_link(env, path).await
    }
}
