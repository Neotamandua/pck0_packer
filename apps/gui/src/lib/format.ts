const UNITS = ["B", "KB", "MB", "GB", "TB"] as const;

export function formatBytes(value: number): string {
  if (!Number.isFinite(value) || value <= 0) {
    return value === 0 ? "0 B" : "—";
  }

  const unitIndex = Math.min(
    Math.floor(Math.log(value) / Math.log(1024)),
    UNITS.length - 1,
  );
  const scaled = value / 1024 ** unitIndex;
  const digits = scaled >= 100 || unitIndex === 0 ? 0 : scaled >= 10 ? 1 : 2;
  return `${scaled.toFixed(digits)} ${UNITS[unitIndex]}`;
}

export function formatNumber(value: number): string {
  return new Intl.NumberFormat(undefined, { maximumFractionDigits: 0 }).format(
    value,
  );
}

export function formatHex(value: number): string {
  return `0x${value.toString(16).toUpperCase().padStart(8, "0")}`;
}

export function fileName(path: string): string {
  const segments = path.split(/[\\/]/);
  return segments.at(-1) || path;
}

export function parentPath(path: string): string {
  const name = fileName(path);
  return path
    .slice(0, Math.max(0, path.length - name.length))
    .replace(/[\\/]$/, "");
}

/**
 * Folder for decoded Lua copies next to a raw extraction folder:
 * `…\lua64\raw` becomes `…\lua64\decoded`, any other folder gets a `-decoded` sibling.
 */
export function decodedSibling(output: string): string {
  const trimmed = output.trim().replace(/[\\/]+$/, "");
  if (!trimmed) return "";
  const separator = trimmed.includes("\\") ? "\\" : "/";
  if (fileName(trimmed).toLowerCase() === "raw") {
    const parent = parentPath(trimmed);
    if (parent) return `${parent}${separator}decoded`;
  }
  return `${trimmed}-decoded`;
}
