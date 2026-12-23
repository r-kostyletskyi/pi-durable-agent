import { useEffect, useState } from "react";

import { Switch } from "@/components/ui/switch";
import { toast } from "@/lib/toast.ts";
import { callAction } from "@/sdk/actions.ts";

import { messageOf } from "../../../shared/guards.ts";
import { type SourceInfo, setSource, sources } from "../refs.ts";

/** One switch per format the picker reads. */
export function SourcesSection() {
    const [list, setList] = useState<SourceInfo[] | null>(null);

    useEffect(() => {
        void (async () => {
            try {
                setList(await callAction(sources, undefined, null));
            } catch (error) {
                toast.error(messageOf(error));
            }
        })();
    }, []);

    if (list === null) {
        return null;
    }

    const toggle = async (name: string, on: boolean) => {
        try {
            setList(await callAction(setSource, { name, on }, null));
        } catch (error) {
            toast.error(messageOf(error));
        }
    };

    return (
        <div className="flex flex-col gap-2">
            {list.map((source) => (
                <div key={source.name} className="flex items-center justify-between gap-3">
                    <span className="flex flex-col">
                        <span className="text-ink">{source.title}</span>
                        <span className="text-meta text-faint">{source.description}</span>
                    </span>
                    <Switch
                        checked={source.on}
                        aria-label={source.title}
                        onCheckedChange={(on) => {
                            void toggle(source.name, on);
                        }}
                    />
                </div>
            ))}
        </div>
    );
}
