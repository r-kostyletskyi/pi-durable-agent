/** The formats the picker lists. A new format is one file that exports a `ProfileSource`, added here. */

import { kiro } from "./kiro.ts";

export type Profile = {
    name: string;
    description: string;
    /** The instructions as the files say now: read only for the active profile, on every request. */
    instructions: () => Promise<string>;
};

export type ProfileSource = {
    /** The prefix of a profile's id and the key the settings switch stores. */
    name: string;
    title: string;
    description: string;
    /** Every profile of this format visible from `cwd`; a file that does not parse is left out. */
    list: (cwd: string) => Promise<Profile[]>;
};

export const SOURCES: readonly ProfileSource[] = [kiro];
