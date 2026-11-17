import { Button } from "@/components/ui/button";

export function SaveBar({
    error,
    disabled,
    saving,
    onSave,
}: {
    error: string | null;
    disabled: boolean;
    saving: boolean;
    onSave: () => void;
}) {
    return (
        <>
            {error === null ? null : (
                <p role="alert" className="text-danger break-words">
                    {error}
                </p>
            )}

            <div>
                <Button disabled={disabled || saving} onClick={onSave}>
                    {saving ? "Saving…" : "Save"}
                </Button>
            </div>
        </>
    );
}
