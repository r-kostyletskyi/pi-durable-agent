# Image limit

Shrinks an image that a provider would refuse, before each request leaves. It answers Anthropic's
"At least one of the image dimensions exceed max allowed size for many-image requests: 3000
pixels": an image that breaks a request stays in the history, so every later turn fails too.

## Usage

Nothing to operate. It is a `GenerationTask.beforeRequest` hook and a `ToolTask.afterTool` hook,
installed and removed live; turn it off in the Extensions dialog to send images exactly as they are.

## Behavior

- **What it walks.** The whole model context, so an attachment, an image a tool returned and an
  image already committed all pass through it. It applies to every provider.
- **Limits.** 2000 px on the longest side and under 4.5 MiB of base64: pi-durable's
  `DEFAULT_IMAGE_LIMITS`, prepared by its pi-images processor (`createNodePiImages`, WebAssembly in
  a worker thread that exits when idle).
- **Untouched images.** An image within both limits, upright, and in the format its bytes are goes
  byte-identical, so its cache prefix is kept. An image under 2000 px is still re-encoded when its
  base64 is too large or its declared type is not what its bytes are.
- **Re-encoding.** The image is turned upright by its EXIF orientation and encoded as PNG or JPEG
  (JPEG first for a JPEG source) at falling qualities, then 3/4 smaller at a time, until it fits.
  BMP becomes PNG. A JPEG result loses transparency.
- **One decode per image.** Results are remembered by MIME type, payload length and a hash of the
  payload (128 of them, oldest evicted, cleared on dispose). A second request carrying an image that
  is being resized waits on the same work. The same image always leaves as the same bytes.
- **It fails open.** An image the decoder cannot read, or one the encoder cannot get under the limit,
  goes as it is. The pass never drops a part and never fails the request.
- **The transcript is not rewritten.** The hook returns replacement messages for that request only.
- **A tool's images are fitted before they are stored.** Pi Durable's fit-images `afterTool` hook
  (`createFitImagesExtension`) fits the images of every result the model gets (an MCP tool, code
  mode's `image()`) to the conversation model's limits, before the result is committed, and adds an
  `info` diagnostic saying what changed. Unlike the request pass, it leaves out an image it cannot
  prepare, with a note: a damaged image in the transcript would fail every later request. `read`
  fits its own images in the core, and so does `POST /api/messages` a person's attachments
  (`server/fit-input.ts`); this request pass then covers older transcripts and a later model with
  smaller limits.

## Native client

Nothing to port: it changes requests on the server, which the native client sends through too.
