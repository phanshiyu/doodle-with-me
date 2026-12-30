// The test tools live in the board's folder; this gives the file there the types it already has.
declare module "*/@playwright/test/index.mjs" {
  export * from "@playwright/test";
}
