# Tags

Lets you name sessions with tags you make yourself, and shows them in the session list.

## Usage

- **Making tags.** The Tags row of the Extensions dialog (`details.tsx`): create a tag with a name
  and a colour, rename or recolour it, drop it. A name is one line of at most 24 characters and may
  not repeat another tag's name, ignoring case. The colour is one of eight theme hues (`red`,
  `peach`, `yellow`, `green`, `teal`, `blue`, `mauve`, `pink`).
- **Putting them on a session.** A session's menu has a Tags submenu with a checkbox per tag; it
  stays open so several can be set at once. A session row shows its first tag and `+N` for the rest.
- **Filtering.** The sidebar's list has a tag filter that keeps every session carrying at least one
  chosen tag. A chosen tag that is later dropped stops filtering.

## Configuration

`tags.json` in the data directory, shared by every device that opens the app:
`{ tags: [{ id, name, color }], sessions: { "<id>": [tagId] } }`. A missing or broken file means no
tags. An entry that names a tag that is not there is dropped when the file is read.

## Behavior

- A tag has an id, so renaming or recolouring keeps the sessions that carry it. Dropping a tag takes
  it off every session.
- Changes to the file are serialised, so two quick clicks do not overwrite each other.
- Actions (in `refs.ts`): `state`, `create`, `rename`, `recolor`, `remove`, `toggle`. `toggle` needs
  the session the call came from.

## Native client

`native/` draws what `web.tsx` and `details.tsx` do: a row's first tag and `+N`, the Tags submenu of a session's
menu (it stays open, a check per tag), the list's tag filter with its count, and the Extensions dialog's page that
makes, recolours, renames and drops tags. It asks the server one request at a time, in order, so each answer is the
whole state after every earlier request and the last one is shown. The tags are read at start, when the window comes
back to the front and when the page opens. A failed toggle is a toast; a failed change on the page is said on the page.

## Limits

A tag has no meaning to the agent; it is a label for you. There is no nesting, ordering or bulk
edit.
