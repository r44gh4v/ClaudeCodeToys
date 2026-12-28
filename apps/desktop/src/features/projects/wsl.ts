/** WSL folders as Windows spells them, for the system's folder dialog. */

/** A distribution's folder on the share Windows reaches it through. */
export function shareFolder(distro: string, inside: string): string {
  return `\\\\wsl.localhost\\${distro}${inside.replaceAll("/", "\\")}`;
}

/** The distribution a share path points into, in either spelling of the share. */
export function distroOfShare(path: string): string | null {
  return /^[\\/]{2}(?:\?[\\/]unc[\\/])?(?:wsl\.localhost|wsl\$)[\\/]([^\\/]+)/i.exec(path)?.[1] ?? null;
}
