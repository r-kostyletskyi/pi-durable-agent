import { ChevronRight } from "lucide-react";
import type { ReactNode } from "react";

import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { ScrollArea } from "@/components/ui/scroll-area";
import type { FolderToolView } from "@/extensions.ts";
import { langOfPath } from "@/lib/highlight.ts";
import { argOf } from "@/lib/step-summary.ts";
import type { Step } from "@/lib/turns.ts";
import { cn } from "@/lib/utils";
import { DiffCard } from "@/ui/diff/diff-card.tsx";
import { CodeBlock } from "@/ui/markdown/code-block.tsx";

function Pre({ children, tone }: { children: string; tone?: "danger" }) {
    return (
        <ScrollArea className="bg-sunken" viewportProps={{ className: "max-h-72" }}>
            <pre
                className={cn(
                    "text-meta px-2.5 py-2 font-mono whitespace-pre-wrap break-all",
                    tone === "danger" ? "text-danger" : "text-muted",
                )}
            >
                {children}
            </pre>
        </ScrollArea>
    );
}

/** A script's code under a line of its own that opens it. */
function Script({ children }: { children: ReactNode }) {
    return (
        <Collapsible className="group/script flex flex-col gap-1.5">
            <CollapsibleTrigger className="text-muted hover:text-ink text-code flex items-center gap-1.5 self-start font-mono">
                <ChevronRight className="text-faint size-3.5 shrink-0 transition-transform group-data-[state=open]/script:rotate-90" />
                script
            </CollapsibleTrigger>
            <CollapsibleContent>{children}</CollapsibleContent>
        </Collapsible>
    );
}

function argsText(name: string, args: unknown): string {
    const command = name === "bash" ? argOf(args, "command") : undefined;

    if (command !== undefined) {
        return `$ ${command}`;
    }

    return args === undefined ? "" : JSON.stringify(args, null, 2);
}

/**
 * What an open step shows: an edit's diff, a written or read file, or else its calls (a script's timeline),
 * its arguments and output.
 */
export function StepBody({
    step,
    views,
    calls,
}: {
    step: Extract<Step, { kind: "tool" }>;
    views: readonly FolderToolView[];
    calls: ReactNode;
}) {
    const output = step.result?.text.trim() ?? "";
    const path = argOf(step.args, "path");
    // A nested call's content is cut and its output gone: it shows as its arguments.
    const content =
        step.nested === true
            ? undefined
            : step.name === "write"
              ? argOf(step.args, "content")
              : step.name === "read" && output !== ""
                ? output
                : undefined;
    const failed = step.status === "error";

    if (!failed && step.result?.diff !== undefined) {
        return <DiffCard diff={step.result.diff} {...(path === undefined ? {} : { path })} />;
    }

    if (!failed && content !== undefined) {
        return (
            <CodeBlock
                code={content}
                lang={langOfPath(path)}
                {...(path === undefined ? {} : { title: path })}
            />
        );
    }

    const text = argsText(step.name, step.args);
    const args =
        views.find((view) => view.id === step.name)?.args(step.args) ??
        (text === "" ? null : <Pre>{text}</Pre>);

    return (
        <>
            {calls}
            {/* A script's calls say what it did; the script itself folds away under them. */}
            {args === null || calls === null ? args : <Script>{args}</Script>}
            {output === "" ? null : (
                <Pre {...(failed ? { tone: "danger" as const } : {})}>{output}</Pre>
            )}
            {step.result?.truncated === true ? (
                <p className="text-meta text-faint">Output cut for the screen.</p>
            ) : null}
        </>
    );
}
