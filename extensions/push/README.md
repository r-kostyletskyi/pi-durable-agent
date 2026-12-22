# Push notifications

Sends a Web Push notification to your devices when Pi finishes an answer. Everything is in this
folder; it uses Pi Durable's `onRunEnd` hook, and the core gives it the session reads, the
`?session=ID` link and the worker facet
([extensions.md](../../docs/extensions.md)).

## Usage

Open Settings, then Notifications. Enter a contact and press "Enable on this device". "Disable on this
device" removes this device only.

- The contact is the VAPID subject that push services use to reach you: an email address or an HTTPS
  address on a public name. It is only the contact; the app itself can run on `localhost` or behind a
  trusted private HTTPS tunnel. It is prefilled with the app's address only when that is public
  HTTPS. Blank, `localhost`, IP addresses and `http` are refused.
- The permission prompt comes from that button, never on load. The VAPID keys are made the first
  time you press it, after the browser allowed notifications.
- The section explains why it is blocked: not a secure context (HTTPS or `localhost`), no push
  support (on iPhone the app must be on the Home Screen), the development server (no worker), or
  notifications denied.
- The title is the conversation's title ("Pi finished" while it has none) and the body is
  "Finished · <folder>". It has no answer or reasoning. The link is `/?session=ID`. The payload is
  encrypted for the device, but the lock screen shows the title.

## Configuration

`push.json` in the data directory holds the keys, the contact and the subscriptions, never any
conversation content. It is written atomically with mode `0600`,
changes run one at a time, and a file that cannot be read is never replaced. Keys and subscriptions
are never logged.

## Behavior

**When it sends**

- A turn counts as finished when its run ends with a final answer whose `stopReason` is `"stop"`
  (Pi Durable's `onRunEnd`). Errors, aborts, tool-only rounds and answers cut off by length send nothing.
- A finished turn waits 5 seconds, then sends only if nobody saw it end and the session is not
  working again. A browser that shows the session, visible and focused, marks it seen
  (`host.sessionSeen`), so working at the computer keeps the phone quiet. A session still counts as
  working while a subagent it started (at any depth) runs, or while that subagent's report is starting
  its next turn (`host.sessionWorking`).
- A session started by another session (a subagent) never sends; its owner reports the job.
- A reload or a restart never sends for old history: only a run that ends while the extension
  is installed counts.

**Subscriptions**

- Accepted only for `https` endpoints on the push services of Chrome (FCM), Firefox, Edge (Windows)
  and Safari (Apple), with no port, credentials or fragment, a 65-byte uncompressed P-256 `p256dh` and
  a 16-byte `auth`.
- A device that answers 404 or 410 is removed; other failures keep it. A send waits 10 seconds at
  most. Encryption and signing come from `web-push`.
- Turning the extension off, or deleting it, removes its hook. A run that ended before that can
  still finish sending.

## Limits

- No badges, approvals from the notification, test button, per-event preferences or background sync.
- Delivery is at-most-once. A crash or restart between a run's end and the send loses that
  notification. Transient send failures are not retried, though the subscription stays saved.
- The API has no authentication: do not expose it to the public internet without access control.
- Delivery from a real push service to a real device is not verified; a synthetic push through
  Chromium's DevTools protocol showed a notification, including with no app page open.
