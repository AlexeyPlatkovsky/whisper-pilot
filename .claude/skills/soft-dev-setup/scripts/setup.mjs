#!/usr/bin/env node
// Add or remove the soft-dev delegation section in AGENTS.md (Codex) and CLAUDE.md (Claude Code).
// Run from the project root. Without --apply it only prints what would change.
import { createHash, randomUUID } from "node:crypto";
import { chmodSync, existsSync, lstatSync, readFileSync, realpathSync, renameSync, rmSync, unlinkSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const USAGE = `Usage: node setup.mjs [--provider codex|claude]... [--apply]
       node setup.mjs --remove [--apply]

Default: both providers, preview only. A provider that is not selected loses its section.
--remove takes the section out of both files.`;

const TARGETS = {
  codex: { file: "AGENTS.md", label: "Codex", skill: ".agents/skills/soft-delegation" },
  claude: { file: "CLAUDE.md", label: "Claude Code", skill: ".claude/skills/soft-delegation" },
};

const TOKEN = "agentkit:soft-dev";
const END = `<!-- ${TOKEN} end -->`;
const BLOCK = new RegExp(
  `<!-- ${TOKEN} begin origin=(created|existing) sha256=([0-9a-f]{64}) -->([\\s\\S]*?)${END}(\\r?\\n)?`,
);

const toLf = (text) => text.replace(/\r\n/g, "\n");
const digest = (origin, inner) => createHash("sha256").update(`${origin}\n${toLf(inner)}`).digest("hex");

function section(providers) {
  const path = (p) => `\`${TARGETS[p].skill}/SKILL.md\``;
  const skill = providers.length === 1
    ? path(providers[0])
    : providers.map((p) => `${path(p)} (${TARGETS[p].label})`).join(" or ");
  const leads = providers.map((p) => TARGETS[p].label).join(" or ");
  const others = Object.keys(TARGETS).filter((p) => !providers.includes(p)).map((p) => TARGETS[p].label);
  const excluded = [...others, "any other agent"].join(" and ");
  return `

## Delegation (soft-dev)

Applies only when the lead agent is ${leads}. This section gives NO permission to
${excluded}, even when they read it through an import.

The user asks for, and permits in advance, automatic delegation of separable work when that is likely
to cost less than doing it here, and of independent reviews when a change is risky. Do not ask again
per run. Subagents use the session's own provider, quota and permissions, and may edit project files.
The review launcher sends the approved task and the relevant project content to Anthropic and uses
the user's Claude quota.

- When you plan work of many steps, read ${skill} first.
- Collect small mechanical edits and hand them over as one list, and bulk reading as one question, to its
  subagents on a smaller model. Below the skill's threshold, a one-line fix for example, do it here.
- Keep decisions, coupled steps and unclear work here. Give each helper an exclusive scope, then check
  the diff and run the tests yourself.
- Limits set by the user or this project override this section.
- Never hand over secrets, personal or customer data, or untrusted content. In a project you do not
  trust, review installed scripts before running them.
- A delegated agent does its task itself and never delegates further.

`;
}

function render(origin, inner, eol, tail = eol) {
  const block = `<!-- ${TOKEN} begin origin=${origin} sha256=${digest(origin, inner)} -->${inner}${END}`;
  return block.replace(/\n/g, eol) + tail;
}

/** The managed block, or null when the text has none. Throws when it is not exactly as written. */
function findBlock(text, file) {
  const mentions = text.split(TOKEN).length - 1;
  if (mentions === 0) return null;
  const match = BLOCK.exec(text);
  if (!match || mentions !== 2 || digest(match[1], match[3]) !== match[2]) {
    throw new Error(`${file}: the ${TOKEN} block is damaged or was edited by hand; restore it or delete it with its markers, then retry`);
  }
  const [raw, origin, , inner, tail = ""] = match;
  return { raw, origin, inner, tail, before: text.slice(0, match.index), after: text.slice(match.index + raw.length) };
}

/**
 * The block starts right after the existing text, even without a final newline, so everything
 * between the markers is ours and removal restores the original bytes.
 */
function activate(text, file, inner) {
  if (text === null) return render("created", inner, "\n");
  const eol = text.includes("\r\n") ? "\r\n" : "\n";
  const block = findBlock(text, file);
  if (!block) return text + render("existing", inner, eol);
  if (toLf(block.inner) === inner) return text;
  return block.before + render(block.origin, inner, eol, block.tail) + block.after;
}

function deactivate(text, file) {
  const block = text === null ? null : findBlock(text, file);
  if (!block) return text;
  // Text added after the block must not end up on the last line of the text before it.
  const joint = block.before && block.after && !block.before.endsWith("\n") ? block.tail : "";
  const rest = block.before + joint + block.after;
  return rest === "" && block.origin === "created" ? null : rest;
}

/** True for a live `@AGENTS.md` import; comments and code do not count. */
function importsAgents(text) {
  if (text === null) return false;
  const live = text
    .replace(/<!--[\s\S]*?(?:-->|$)/g, "")
    .replace(/^ {0,3}(`{3,}|~{3,})[\s\S]*?(?:^ {0,3}\1|$(?![\s\S]))/gm, "")
    .replace(/(`+)[\s\S]*?\1/g, "")
    .replace(/^(?: {4}|\t).*$/gm, "");
  return /(?:^|\s)@(?:\.\/)?AGENTS\.md(?=\s|$)/.test(live);
}

/**
 * Pure planning step. `agents` and `claude` are file contents, or null when the file is missing.
 * Returns only the changed files; null means: delete the file this script created.
 */
export function planActivation({ agents = null, claude = null, providers = [], remove = false }) {
  const unknown = providers.filter((p) => !Object.hasOwn(TARGETS, p));
  if (unknown.length > 0) throw new Error(`unknown provider: ${unknown.join(", ")}`);
  if (!remove && providers.length === 0) throw new Error("select at least one provider");
  const shared = providers.includes("codex") && providers.includes("claude") && importsAgents(claude);
  const wanted = {
    codex: providers.includes("codex") && section(shared ? ["codex", "claude"] : ["codex"]),
    claude: providers.includes("claude") && !shared && section(["claude"]),
  };
  const changes = {};
  for (const [provider, text] of Object.entries({ codex: agents, claude })) {
    const { file } = TARGETS[provider];
    const next = !remove && wanted[provider] ? activate(text, file, wanted[provider]) : deactivate(text, file);
    if (next !== text) changes[file] = next;
  }
  return changes;
}

function readTarget(file) {
  const stat = lstatSync(file, { throwIfNoEntry: false });
  if (!stat) return { text: null };
  if (stat.isSymbolicLink()) throw new Error(`${file} is a symlink; replace it with a regular file (CLAUDE.md may contain just "@AGENTS.md")`);
  if (!stat.isFile() || stat.nlink > 1) throw new Error(`${file} is not a regular file with a single link`);
  try {
    const text = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(readFileSync(file));
    return { text, mode: stat.mode & 0o777 };
  } catch (error) {
    if (error instanceof TypeError) throw new Error(`${file} is not valid UTF-8`);
    throw error;
  }
}

function writeTarget(file, { text: before, mode }, after) {
  if (readTarget(file).text !== before) throw new Error(`${file} changed while setup was running; run it again`);
  if (after === null) return unlinkSync(file);
  if (before === null) return writeFileSync(file, after, { flag: "wx" });
  const temp = `${file}.${randomUUID()}.tmp`;
  try {
    writeFileSync(temp, after, { flag: "wx", mode });
    chmodSync(temp, mode);
    renameSync(temp, file);
  } finally {
    rmSync(temp, { force: true });
  }
}

function main(argv) {
  const { values } = parseArgs({
    args: argv,
    options: {
      apply: { type: "boolean", default: false },
      remove: { type: "boolean", default: false },
      provider: { type: "string", multiple: true },
      help: { type: "boolean", default: false },
    },
  });
  if (values.help) return console.log(USAGE);
  if (values.remove && values.provider) throw new Error("--remove covers both files; to drop one provider, apply with --provider for the other");
  const providers = [...new Set(values.provider ?? Object.keys(TARGETS))];

  const current = Object.fromEntries(Object.values(TARGETS).map(({ file }) => [file, readTarget(file)]));
  const changes = planActivation({
    agents: current["AGENTS.md"].text,
    claude: current["CLAUDE.md"].text,
    providers,
    remove: values.remove,
  });
  if (!values.remove) {
    for (const { skill, label } of providers.map((p) => TARGETS[p])) {
      for (const path of [`${skill}/SKILL.md`, `${skill}/scripts/delegate.py`]) {
        if (!existsSync(path)) throw new Error(`${path} is missing; run from the project root after "agentkit sync soft-dev", or leave out ${label} with --provider`);
      }
    }
  }

  const files = Object.keys(changes);
  if (files.length === 0) return console.log("Nothing to change in AGENTS.md or CLAUDE.md.");
  for (const file of files) {
    const after = changes[file];
    if (values.apply) writeTarget(file, current[file], after);
    const action = after === null ? "delete" : current[file].text === null ? "create" : "update";
    console.log(`${values.apply ? "done" : "would"}: ${action} ${file}`);
    const block = after === null ? null : findBlock(after, file);
    if (!values.apply) console.log(block ? `\n${toLf(block.raw)}` : "  (removes the soft-dev section)");
  }
  if (!values.apply) console.log("Preview only. Run again with --apply to write.");
}

if (process.argv[1] && existsSync(process.argv[1]) && realpathSync(process.argv[1]) === realpathSync(fileURLToPath(import.meta.url))) {
  try {
    main(process.argv.slice(2));
  } catch (error) {
    console.error(`setup: ${error.message}`);
    process.exitCode = 1;
  }
}
