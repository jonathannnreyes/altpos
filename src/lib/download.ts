/** Saves bytes from Rust (e.g. an .xlsx file) through the browser's download. */
export function downloadBytes(name: string, mime: string, bytes: number[]) {
  const url = URL.createObjectURL(new Blob([new Uint8Array(bytes)], { type: mime }));
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  a.click();
  // Give the download a moment to start before releasing the data.
  window.setTimeout(() => URL.revokeObjectURL(url), 30_000);
}

/** A chosen file's contents as a plain byte array for invoke(). */
export async function fileBytes(file: File): Promise<number[]> {
  return Array.from(new Uint8Array(await file.arrayBuffer()));
}
