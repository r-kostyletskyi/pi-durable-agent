import { useState } from "react";

import { Button } from "@/components/ui/button.tsx";

/**
 * The sign-in of one server: a button, then a link to the sign-in page. The link is a plain anchor
 * because a window opened after an await is closed by the browser's popup blocker.
 */
export function SignIn({
    name,
    disabled,
    onSignIn,
}: {
    name: string;
    disabled: boolean;
    onSignIn: (name: string) => Promise<string | undefined>;
}) {
    const [url, setUrl] = useState<string | undefined>();

    return url === undefined ? (
        <Button
            size="sm"
            disabled={disabled}
            onClick={() => {
                void onSignIn(name).then(setUrl);
            }}
        >
            Sign in
        </Button>
    ) : (
        <Button asChild variant="ghost" size="sm" className="shrink-0">
            <a href={url} target="_blank" rel="noreferrer noopener">
                Open sign-in page
            </a>
        </Button>
    );
}
