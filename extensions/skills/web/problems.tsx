import type { SettingsProps } from "@/sdk/types.ts";

import { Pending } from "./pending.tsx";
import { useView } from "./use-view.ts";

export function Problems({ session }: SettingsProps) {
    const { view, error } = useView(session);

    if (view === null) {
        return <Pending error={error} />;
    }

    if (view.problems.length === 0) {
        return <p className="text-meta text-faint">No problems.</p>;
    }

    return (
        <ul className="text-meta flex flex-col gap-2">
            {view.problems.map((problem, index) => (
                // Problems have no identity beyond their place in the list Pi returned.
                <li
                    key={`${problem.message}:${problem.path ?? ""}:${String(index)}`}
                    className="border-edge-soft rounded-card flex flex-col gap-1 border p-2"
                >
                    <span className="text-warn">{problem.kind}</span>
                    <span className="text-ink break-words">{problem.message}</span>
                    {problem.path === undefined ? null : (
                        <span className="text-faint font-mono break-all">{problem.path}</span>
                    )}
                </li>
            ))}
        </ul>
    );
}
