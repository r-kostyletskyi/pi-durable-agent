import { CircleAlert } from "lucide-react";
import { useState } from "react";

import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from "@/components/ui/alert-dialog.tsx";
import { Alert } from "@/components/ui/alert.tsx";
import { Button } from "@/components/ui/button.tsx";
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog.tsx";
import {
    Item,
    ItemActions,
    ItemContent,
    ItemDescription,
    ItemTitle,
} from "@/components/ui/item.tsx";
import { callAction } from "@/sdk/actions.ts";

import { messageOf } from "../../../shared/guards.ts";
import { spendReset, type ResetGrant } from "../refs.ts";

const DATE = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" });

function describe(grant: ResetGrant): string {
    const parts = [`${String(grant.left)} of ${String(grant.total)} left`];

    if (grant.endsAt !== null) {
        parts.push(`use by ${DATE.format(grant.endsAt)}`);
    }

    if (grant.left > 0 && !grant.usable) {
        parts.push(grant.reason ?? "not usable now");
    }

    return parts.join(" · ");
}

/** A provider's limit-reset grants, unused first; one is spent only after a second question. */
export function ResetsDialog({
    grants,
    open,
    onOpenChange,
    onSpent,
}: {
    grants: ResetGrant[];
    open: boolean;
    onOpenChange: (open: boolean) => void;
    /** A reset was spent: the limits and the grants are stale. */
    onSpent: () => void;
}) {
    const [asking, setAsking] = useState<ResetGrant | null>(null);
    const [spending, setSpending] = useState(false);
    const [failure, setFailure] = useState<string | null>(null);
    // The spent ones stay below the rest, as a record.
    const sorted = grants.toSorted((a, b) => Number(a.left === 0) - Number(b.left === 0));

    return (
        <>
            <Dialog open={open} onOpenChange={onOpenChange}>
                <DialogContent className="bg-panel text-meta sm:max-w-md">
                    <DialogHeader>
                        <DialogTitle>Limit resets</DialogTitle>
                        <DialogDescription>
                            A reset refills the limits it names at once.
                        </DialogDescription>
                    </DialogHeader>
                    <div className="overflow-y-auto p-1">
                        {sorted.map((grant) => (
                            <Item key={grant.id}>
                                <ItemContent>
                                    <ItemTitle
                                        className={`whitespace-normal ${grant.left === 0 ? "text-faint" : ""}`}
                                    >
                                        {grant.label}
                                    </ItemTitle>
                                    <ItemDescription className="whitespace-normal">
                                        {describe(grant)}
                                    </ItemDescription>
                                </ItemContent>
                                {grant.left === 0 ? null : (
                                    <ItemActions>
                                        <Button
                                            size="sm"
                                            disabled={!grant.usable}
                                            onClick={() => {
                                                setFailure(null);
                                                setAsking(grant);
                                            }}
                                        >
                                            Use
                                        </Button>
                                    </ItemActions>
                                )}
                            </Item>
                        ))}
                    </div>
                </DialogContent>
            </Dialog>
            <AlertDialog
                open={asking !== null}
                onOpenChange={(next) => {
                    if (!next && !spending) {
                        setAsking(null);
                    }
                }}
            >
                <AlertDialogContent>
                    {/* The notice stands in for the line under the header. */}
                    <AlertDialogHeader className={failure === null ? undefined : "border-b-0"}>
                        <AlertDialogTitle>Use this reset?</AlertDialogTitle>
                        <AlertDialogDescription>
                            {asking?.label}. It refills your limits now and cannot be undone.
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    {failure === null ? null : (
                        <Alert className="mx-3 mb-1">
                            <CircleAlert />
                            <span className="min-w-0">{failure}</span>
                        </Alert>
                    )}
                    <AlertDialogFooter>
                        <AlertDialogCancel disabled={spending}>No</AlertDialogCancel>
                        <AlertDialogAction
                            variant="primary"
                            disabled={spending}
                            onClick={(event) => {
                                // The answer is the spend: the question closes once it returns.
                                event.preventDefault();

                                if (asking === null) {
                                    return;
                                }

                                setSpending(true);
                                setFailure(null);

                                void (async () => {
                                    try {
                                        await callAction(spendReset, { id: asking.id }, null);
                                        setAsking(null);
                                    } catch (error) {
                                        setFailure(messageOf(error));
                                    } finally {
                                        setSpending(false);
                                        // A failed claim may still have gone through: read again either way.
                                        onSpent();
                                    }
                                })();
                            }}
                        >
                            {spending ? "Using…" : "Yes, use it"}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </>
    );
}
