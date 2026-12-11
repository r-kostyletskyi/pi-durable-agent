import { Quote } from "lucide-react";
import { type PointerEvent, useEffect, useState } from "react";

import { Button } from "@/components/ui/button";
import { Hint } from "@/components/ui/tooltip";
import { useSelectionItems } from "@/extensions.ts";

type Props = {
    /** Takes the words the person picked; they land above the composer. */
    onQuote: (text: string) => void;
};

type Picked = { text: string; left: number; top: number; below: boolean };

const GAP = 8;
/** The Quote button's own width: the bar's until it has been measured, so it never leaves the window on the right. */
const WIDTH = 88;
/** The height below which there is no room above the selection. */
const TOP = 56;

/** The answer a node sits in, if any: the shape the transcript marks its words with. */
function answerOf(node: Node | null): Element | null {
    const element = node instanceof Element ? node : (node?.parentElement ?? null);

    return element === null ? null : element.closest("[data-quoteable]");
}

/** What a selection holds, when both ends of it lie inside an answer and not anywhere else on the page. */
function selectedText(): string | undefined {
    const selection = document.getSelection();

    if (selection === null || selection.isCollapsed || selection.rangeCount === 0) {
        return undefined;
    }

    if (answerOf(selection.anchorNode) === null || answerOf(selection.focusNode) === null) {
        return undefined;
    }

    const text = selection.toString().trim();

    return text === "" ? undefined : text;
}

/**
 * The Quote button, and the extensions' buttons beside it, that follow a selection inside an answer: above it, or
 * below when the top of the window has no room. It keeps the selection, so a tap reads the words that were picked.
 */
export function SelectionQuote({ onQuote }: Props) {
    const [picked, setPicked] = useState<Picked | null>(null);
    const items = useSelectionItems();
    const [width, setWidth] = useState(WIDTH);

    useEffect(() => {
        const show = (): void => {
            const text = selectedText();
            const selection = document.getSelection();

            if (text === undefined || selection === null) {
                setPicked(null);

                return;
            }

            const box = selection.getRangeAt(0).getBoundingClientRect();

            // Scrolled out of the window: there is nothing left to point at.
            if (box.bottom < 0 || box.top > window.innerHeight) {
                setPicked(null);

                return;
            }

            const below = box.top < TOP;

            setPicked({
                text,
                // Corner to corner: past the right edge of the words, off the end of the line rather than over it.
                left: box.right + GAP,
                top: below ? box.bottom + GAP : box.top - GAP,
                below,
            });
        };

        document.addEventListener("selectionchange", show);
        // A scroll moves the words, and the button goes with them; a tap elsewhere clears the selection itself.
        document.addEventListener("scroll", show, true);

        return () => {
            document.removeEventListener("selectionchange", show);
            document.removeEventListener("scroll", show, true);
        };
    }, []);

    if (picked === null) {
        return null;
    }

    // The press itself, not the click after it: iOS only opens the keyboard for a focus asked for during the
    // touch, and a focus asked for later shows a frame but no caret. Preventing the default keeps the
    // selection from clearing before the words are read.
    const press = (event: PointerEvent, run: (text: string) => void): void => {
        if (event.button !== 0) {
            return;
        }

        event.preventDefault();
        const text = picked.text;

        document.getSelection()?.removeAllRanges();
        setPicked(null);
        run(text);
    };

    return (
        <div
            ref={(node) => {
                if (node !== null) {
                    setWidth(node.offsetWidth);
                }
            }}
            style={{
                left: Math.min(picked.left, window.innerWidth - GAP - width),
                top: picked.top,
                transform: `translate(0, ${picked.below ? "0" : "-100%"})`,
            }}
            className="border-edge bg-panel shadow-float fixed z-30 flex border"
        >
            <Hint label="Quote this in the composer">
                <Button
                    variant="ghost"
                    onPointerDown={(event) => {
                        press(event, onQuote);
                    }}
                    className="text-ink px-2 py-1"
                >
                    <Quote className="text-accent size-3.5" />
                    Quote
                </Button>
            </Hint>
            {items.map(({ folder, id, label, icon: Icon, run }) => (
                <Button
                    key={`${folder}/${id}`}
                    variant="ghost"
                    onPointerDown={(event) => {
                        press(event, run);
                    }}
                    className="text-ink px-2 py-1"
                >
                    <Icon className="text-accent size-3.5" />
                    {label}
                </Button>
            ))}
        </div>
    );
}
