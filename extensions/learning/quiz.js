/*
 * The quiz widget of the learning extension, loaded by a lesson page from
 * /api/extensions/learning/http/quiz.js. It collects the answers of every <form data-quiz> and
 * posts them to the page that frames the lesson. It has no dependencies and sets no colours.
 */
(() => {
    "use strict";

    const SENT = "Sent \u2014 answer in chat";
    const EMPTY = "Answer at least one question first";

    const ready = (run) => {
        if (document.readyState === "loading") {
            document.addEventListener("DOMContentLoaded", run);
        } else {
            run();
        }
    };

    const textOf = (node) => (node?.textContent ?? "").replace(/\s+/g, " ").trim();

    /** The label text of the checked radio button, or "" while nothing is chosen. */
    const chosen = (form) => {
        const input = form.querySelector('input[type="radio"]:checked');

        if (!input) {
            return "";
        }

        const label = textOf(input.labels?.[0]);

        return label === "" ? input.value : label;
    };

    const answerOf = (form) => {
        const radio = chosen(form);

        return radio === "" ? (form.querySelector("textarea")?.value.trim() ?? "") : radio;
    };

    const questionOf = (form) => {
        const text = textOf(form.querySelector("[data-question]"));

        return text === "" ? (form.getAttribute("data-quiz") ?? "") : text;
    };

    const collect = () =>
        [...document.querySelectorAll("form[data-quiz]")].map((form) => ({
            question: questionOf(form),
            answer: answerOf(form),
        }));

    const SCHEME = /^([a-z][a-z0-9+.-]*:|\/\/)/i;
    const WORKSPACE = /\/lesson\/[^/]+\/(.+)$/;

    /**
     * The lesson a link opens, as the file name in lessons/ or else the path in the workspace; null
     * for a link that is not a relative one to an .html page of this workspace.
     */
    const lessonOf = (href) => {
        const path = href.split(/[?#]/)[0];

        if (href.startsWith("#") || SCHEME.test(href) || !/\.html$/i.test(path)) {
            return null;
        }

        try {
            const found = WORKSPACE.exec(new URL(path, document.baseURI).pathname);

            if (!found) {
                return null;
            }

            const file = decodeURIComponent(found[1]);

            return file.startsWith("lessons/") && !file.slice(8).includes("/")
                ? file.slice(8)
                : file;
        } catch {
            return null;
        }
    };

    // The frame cannot load another page itself, so the page around it is asked to open it.
    document.addEventListener("click", (event) => {
        const link = event.target instanceof Element ? event.target.closest("a[href]") : null;
        const file = link ? lessonOf(link.getAttribute("href") ?? "") : null;

        if (file !== null) {
            event.preventDefault();
            window.parent.postMessage({ type: "learning.open", file }, "*");
        }
    });

    ready(() => {
        const button = document.querySelector("button[data-quiz-submit]");

        if (!button) {
            return;
        }

        const note = document.createElement("span");

        note.setAttribute("role", "status");
        note.setAttribute("aria-live", "polite");
        button.insertAdjacentElement("afterend", note);
        button.type = "button";

        button.addEventListener("click", () => {
            const answers = collect();

            if (answers.every((each) => each.answer === "")) {
                note.textContent = EMPTY;

                return;
            }

            window.parent.postMessage(
                { type: "learning.quiz", lesson: document.title, answers },
                "*",
            );
            button.disabled = true;
            note.textContent = SENT;
        });

        // Enter in a field must not submit the form and reload the lesson.
        document.addEventListener("submit", (event) => {
            if (event.target instanceof HTMLFormElement && event.target.hasAttribute("data-quiz")) {
                event.preventDefault();
            }
        });
    });
})();
