//! What the app does from inside a WSL distribution.
//!
//! Files are read through the `\\wsl.localhost` share, but two things have to
//! happen on the Linux side: saving, so that owner, permissions and the atomic
//! rename follow Linux rules, and following links, which Windows cannot do.
//! Each starts `wsl.exe` once. The scripts are constants in this file: paths,
//! permissions and sizes reach them as positional arguments and content on
//! standard input, so nothing a user or a file chose is ever part of the
//! script text. They must run in `dash` and BusyBox `sh`.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use cct_application::config::sha256_hex;
use cct_application::ports::{PortError, PortResult, ProcessOutput};
use cct_contracts::dto::EnvironmentInfo;
use cct_domain::pathutil::{PathStyle, normalize, parent};

/// Replaces `$1` with standard input through the temporary file `$3`.
/// `$2` is the folder, `$4` the permission bits or `-` to keep what a file
/// there has (or would get), `$5` what the file must still hold (`-` for
/// anything, `absent`, or a SHA-256) and `$6` the number of bytes to expect,
/// so that input cut off on the way is never taken for the whole content.
const WRITE_SCRIPT: &str = r#"
target=$1 dir=$2 temp=$3 mode=$4 want=$5 size=$6
done=
trap '[ -n "$done" ] || rm -f -- "$temp"' EXIT
trap 'exit 130' HUP INT TERM PIPE
mkdir -p -- "$dir" || exit 1
if [ -d "$target" ]; then echo "there is a folder where the file should be" >&2; exit 1; fi
# Copying keeps the owner; an empty new file shows what a new file gets here.
if [ -e "$target" ]; then
  cp -p -- "$target" "$temp" || exit 1
  usual=$(stat -c %a -- "$temp") || exit 1
else
  : > "$temp" || exit 1
  usual=$(stat -c %a -- "$temp") || exit 1
  # Made again closed to others, so nobody can open it before it is closed.
  rm -f -- "$temp" || exit 1
  (umask 077 && : > "$temp") || exit 1
fi
chmod 600 -- "$temp" || echo "the temporary file could not be closed to others" >&2
dd of="$temp" conv=fsync status=none || exit 1
got=$(stat -c %s -- "$temp") || exit 1
[ "$got" = "$size" ] || exit 94
[ "$mode" != - ] || mode=$usual
if ! chmod "$mode" -- "$temp"; then
  # Some mounted drives refuse chmod. That matters only for private content
  # that others could then read.
  case $mode in
    *00|0) case $(stat -c %a -- "$temp") in *00|0) ;; *) exit 1 ;; esac ;;
  esac
fi
case $want in
  -) ;;
  absent) if [ -e "$target" ] || [ -L "$target" ]; then exit 93; fi ;;
  *)
    [ -f "$target" ] || exit 93
    sum=$(sha256sum < "$target") || exit 1
    [ "${sum%% *}" = "$want" ] || exit 93 ;;
esac
mv -f -- "$temp" "$target" || exit 1
done=1
# The rename is not on disk until its folder is.
sync "$dir" 2>/dev/null
exit 0
"#;
/// The exit codes [`WRITE_SCRIPT`] gives a meaning to.
const CHANGED: i32 = 93;
const SHORT: i32 = 94;

/// Prints, for each path given, `real=` with where it really leads and a NUL,
/// or `real=` alone when that cannot be told (links in a circle). It follows
/// the links itself: BusyBox has no `realpath -m`, and its `readlink -f` gets
/// a relative link that leads nowhere wrong.
const RESOLVE_SCRIPT: &str = r#"
for path in "$@"; do
  rest=$path real= hops=0
  while [ -n "$rest" ]; do
    part=${rest%%/*}
    case $rest in */*) rest=${rest#*/} ;; *) rest= ;; esac
    case $part in
      ''|.) continue ;;
      ..) real=${real%/*}; continue ;;
    esac
    if [ ! -L "$real/$part" ]; then real=$real/$part; continue; fi
    hops=$((hops + 1))
    # The dot keeps a line break at the end of a target from being lost.
    if [ "$hops" -gt 40 ] || ! link=$(readlink -- "$real/$part" && echo .); then real=?; break; fi
    link=${link%??}
    case $link in /*) real= ;; esac
    rest=$link${rest:+/$rest}
  done
  case $real in '?') real= ;; '') real=/ ;; esac
  printf 'real=%s\000' "$real"
done
"#;

/// How long a link's target is remembered for reading. A listing asks for
/// the same linked folder once per file in it.
const LINK_MEMORY: Duration = Duration::from_secs(5);
/// A path is not followed through more links than this.
const MAX_HOPS: usize = 8;

/// Runs one program inside a distribution. A trait, so that what the app
/// asks of a distribution can be checked without one.
#[async_trait]
pub(crate) trait Distro: Sync {
    async fn run(&self, env: &EnvironmentInfo, program: &str, args: &[&str], input: Option<&[u8]>) -> PortResult<ProcessOutput>;
}

/// The error a failed program inside a distribution stands for.
pub(crate) fn failure(program: &str, output: &ProcessOutput) -> PortError {
    let said = output.stderr.trim();
    if said.contains("Permission denied") { PortError::PermissionDenied(said.to_owned()) } else { PortError::Io(format!("{program} failed: {said}")) }
}

/// Saves `content` to `path` in one process. With `expected`, only while the
/// file still holds that (`None`: does not exist), compared right before the
/// rename.
pub(crate) async fn write_atomic(
    distro: &dyn Distro,
    env: &EnvironmentInfo,
    path: &str,
    content: &[u8],
    mode: Option<u32>,
    expected: Option<Option<&[u8]>>,
) -> PortResult<()> {
    let dir = parent(PathStyle::Posix, path).ok_or_else(|| PortError::Io(format!("{path} has no parent folder")))?;
    let temp = format!("{path}.cct-{}.tmp", uuid::Uuid::new_v4().simple());
    let mode = mode.map_or_else(|| "-".to_owned(), |mode| format!("{:o}", mode & 0o777));
    let want = match expected {
        None => "-".to_owned(),
        Some(None) => "absent".to_owned(),
        Some(Some(held)) => sha256_hex(held),
    };
    let size = content.len().to_string();
    let args = ["-c", WRITE_SCRIPT, "cct-write", path, &dir, &temp, &mode, &want, &size];
    let output = match distro.run(env, "sh", &args, Some(content)).await {
        Ok(output) => output,
        Err(error) => {
            // The script was stopped from outside, so it could not tidy up.
            let _ = distro.run(env, "rm", &["-f", "--", &temp], None).await;
            return Err(error);
        }
    };
    match output.exit_code {
        Some(0) => {
            if !output.stderr.trim().is_empty() {
                tracing::warn!(path, detail = output.stderr.trim(), "saved, with a warning");
            }
            Ok(())
        }
        Some(CHANGED) => Err(PortError::Changed),
        Some(SHORT) => Err(PortError::Io(format!("Only part of {path} arrived, so it was left as it was."))),
        _ => Err(failure("saving", &output)),
    }
}

/// The most characters of paths handed to one process: Windows limits a
/// command line to 32767.
const ARGUMENT_BUDGET: usize = 8000;

/// The permission bits of files that are there, in as few processes as the
/// command line allows.
pub(crate) async fn modes(distro: &dyn Distro, env: &EnvironmentInfo, paths: &[String]) -> PortResult<Vec<Option<u32>>> {
    let mut modes = Vec::with_capacity(paths.len());
    let mut rest = paths;
    while !rest.is_empty() {
        let mut length = 0;
        let fitting = rest.iter().take_while(|path| {
            length += path.len() + 3;
            length <= ARGUMENT_BUDGET
        });
        let (now, later) = rest.split_at(fitting.count().max(1));
        let mut args = vec!["-L", "-c", "%a", "--"];
        args.extend(now.iter().map(String::as_str));
        let output = distro.run(env, "stat", &args, None).await?;
        if !output.success() {
            return Err(failure("stat", &output));
        }
        let answers: Vec<Option<u32>> = output.stdout.lines().map(|line| u32::from_str_radix(line.trim(), 8).ok().map(|mode| mode & 0o777)).collect();
        if answers.len() != now.len() {
            return Err(PortError::Io("The permissions could not be read from the distribution.".to_owned()));
        }
        modes.extend(answers);
        rest = later;
    }
    Ok(modes)
}

/// Where each of `paths` really leads inside the distribution. `None` when
/// that cannot be told, or when the answer is a name this app cannot work
/// with: one with a line break, or with a backslash, which Windows would read
/// as a separator and so open another file than the one that was checked.
pub(crate) async fn resolve(distro: &dyn Distro, env: &EnvironmentInfo, paths: &[String]) -> PortResult<Vec<Option<String>>> {
    let mut args = vec!["-c", RESOLVE_SCRIPT, "cct-resolve"];
    args.extend(paths.iter().map(String::as_str));
    let output = distro.run(env, "sh", &args, None).await?;
    if !output.success() {
        return Err(failure("resolving a link", &output));
    }
    let mut answers: Vec<&str> = output.stdout.split('\0').collect();
    if answers.pop() != Some("") || answers.len() != paths.len() {
        return Err(PortError::Io("Where the links lead could not be read from the distribution.".to_owned()));
    }
    Ok(answers
        .into_iter()
        .map(|answer| {
            let real = answer.strip_prefix("real=")?;
            // A backslash would be a folder boundary to Windows, which reads the
            // file, so such an answer is not a path either.
            (real.starts_with('/') && !real.contains(['\n', '\\'])).then(|| normalize(PathStyle::Posix, real))
        })
        .collect())
}

/// The error for a path whose links cannot be followed: it is left alone.
pub(crate) fn unknown_target(path: &str) -> PortError {
    PortError::Io(format!("Where the link at {path} leads cannot be told, so it is left alone."))
}

/// The first part of `path`, from the root down, that is a link.
pub(crate) fn first_link(path: &str, is_link: impl Fn(&str) -> bool) -> Option<&str> {
    let ends = path.char_indices().filter(|(at, c)| *c == '/' && *at > 0).map(|(at, _)| at);
    ends.chain([path.len()]).map(|end| &path[..end]).find(|part| is_link(part))
}

/// When a link was asked about, and where it led.
type Remembered = (Instant, Option<String>);

/// Where links lead, remembered briefly. Only reading uses the memory:
/// safety checks and writes always ask again.
#[derive(Debug, Default)]
pub(crate) struct LinkMemory(Mutex<HashMap<(String, String), Remembered>>);

impl LinkMemory {
    pub(crate) fn clear(&self) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).clear();
    }

    fn known(&self, env: &EnvironmentInfo, link: &str) -> Option<Option<String>> {
        let memory = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let (at, target) = memory.get(&(env.id.to_string(), link.to_owned()))?;
        (at.elapsed() < LINK_MEMORY).then(|| target.clone())
    }

    /// The targets of `links`, asking the distribution once for all that are
    /// not remembered.
    pub(crate) async fn targets(&self, distro: &dyn Distro, env: &EnvironmentInfo, links: &[String]) -> PortResult<Vec<Option<String>>> {
        let unknown: Vec<String> = links.iter().filter(|link| self.known(env, link).is_none()).cloned().collect();
        let mut found = HashMap::new();
        if !unknown.is_empty() {
            let targets = resolve(distro, env, &unknown).await?;
            let mut memory = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            for (link, target) in unknown.into_iter().zip(targets) {
                memory.insert((env.id.to_string(), link.clone()), (Instant::now(), target.clone()));
                found.insert(link, target);
            }
        }
        Ok(links.iter().map(|link| found.get(link).cloned().or_else(|| self.known(env, link)).flatten()).collect())
    }

    /// `path` with every link on the way followed, for reading. Nothing is
    /// started for a path with no link in it.
    pub(crate) async fn follow(&self, distro: &dyn Distro, env: &EnvironmentInfo, path: &str, is_link: impl Fn(&str) -> bool + Send) -> PortResult<String> {
        let mut current = normalize(PathStyle::Posix, path);
        for _ in 0..MAX_HOPS {
            let Some(link) = first_link(&current, &is_link).map(str::to_owned) else { break };
            let target = self.targets(distro, env, std::slice::from_ref(&link)).await?.remove(0).ok_or_else(|| unknown_target(&link))?;
            if target == link {
                break;
            }
            current = normalize(PathStyle::Posix, &format!("{target}{}", &current[link.len()..]));
        }
        Ok(current)
    }
}

#[cfg(test)]
mod tests;
