// Stands in for Excalidraw's Mermaid import, whose dependencies have known vulnerabilities.
export const parseMermaidToExcalidraw = () =>
  Promise.reject(new Error("Mermaid import is left out of this board."));
