// Quick ask window: one input, the answer streams here, Esc hides, link opens the main window.
import { invoke, follow, unfollow } from "./api.js";
import { S } from "./strings.js";
import * as stream from "./stream.js";
import { commandError, errorText } from "./format.js";
import { quickSend } from "./quickask.js";

const q = document.getElementById("q");
const answer = document.getElementById("answer");
const status = document.getElementById("status");
const open = document.getElementById("open");
const choose = document.getElementById("choose");
q.placeholder = S.quickPlaceholder;
open.textContent = S.openInMain;
choose.textContent = S.chooseModelButton;

let view = stream.initial(null);

function render() {
  answer.textContent = stream.lastAnswer(view);
  const err = view.entries.findLast?.((e) => e.kind === "error");
  const approvals = stream.pendingApprovals(view);
  if (err) status.textContent = errorText(err.errorClass, err.message);
  else if (approvals.length) status.textContent = `${S.approvalTitle}: ${approvals[0].tool}`;
  else if (view.connection === "reconnecting") status.textContent = S.reconnecting;
  else status.textContent = stream.running(view) ? "…" : "";
}

q.addEventListener("keydown", async (e) => {
  if (e.key === "Escape") {
    await invoke("hide_quick");
  } else if (e.key === "Enter" && !e.isComposing && q.value.trim()) {
    const text = q.value.trim();
    q.disabled = true;
    try {
      // a new thread with the default model; without one nothing is sent
      // create → follow → send: the answer streams from its first delta (add-memory-ui 1.6)
      const r = await quickSend(text, invoke, async (threadId) => {
        await unfollow();
        view = stream.initial(threadId);
        open.hidden = false;
        render();
        await follow(threadId, 0, (item) => {
          stream.apply(view, item);
          render();
        });
      });
      choose.hidden = !r.needsModel;
      if (r.needsModel) {
        status.textContent = S.chooseModelTitle;
        return;
      }
      q.value = "";
    } catch (err) {
      status.textContent = commandError(err);
    } finally {
      q.disabled = false;
      q.focus();
    }
  }
});

choose.onclick = () => {
  choose.hidden = true;
  status.textContent = "";
  invoke("choose_model");
};

open.onclick = () => {
  if (view.threadId) invoke("open_in_main", { threadId: view.threadId });
};

window.addEventListener("focus", () => q.focus());
