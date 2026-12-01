/**
 * Prints a complete HTML document through a hidden iframe, so the page itself
 * isn't printed. The Windows print dialog offers "Microsoft Print to PDF".
 */
export function printHtml(html: string) {
  const frame = document.createElement("iframe");
  frame.setAttribute("aria-hidden", "true");
  frame.style.position = "fixed";
  frame.style.width = "0";
  frame.style.height = "0";
  frame.style.border = "0";
  frame.addEventListener("load", () => {
    const win = frame.contentWindow;
    if (!win) return;
    win.focus();
    win.print();
    // Leave the frame long enough for the print dialog to read it.
    window.setTimeout(() => frame.remove(), 60_000);
  });
  frame.srcdoc = html;
  document.body.appendChild(frame);
}
