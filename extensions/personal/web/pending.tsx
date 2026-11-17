/** What a subsection shows until its part is loaded: the wait, or why there is nothing to edit. */
export function Pending({ error }: { error: string | null }) {
    return error === null ? (
        <p className="text-meta text-faint">Loading…</p>
    ) : (
        <p role="alert" className="text-meta text-danger break-words">
            {error}
        </p>
    );
}
