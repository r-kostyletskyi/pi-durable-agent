/** Whether a key press opens the find bar: ⌘F on macOS, Ctrl+Shift+F elsewhere, where plain Ctrl+F is the shell's. */
export function isFindKey(
    event: Pick<KeyboardEvent, "type" | "code" | "ctrlKey" | "shiftKey" | "altKey" | "metaKey">,
    mac: boolean,
): boolean {
    if (event.type !== "keydown" || event.code !== "KeyF" || event.altKey) {
        return false;
    }

    return mac
        ? event.metaKey && !event.ctrlKey && !event.shiftKey
        : event.ctrlKey && event.shiftKey && !event.metaKey;
}
