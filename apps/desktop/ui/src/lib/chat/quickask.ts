// Send logic for new threads, ported from `public/legacy/quickask.js` (pure; tests in
// quickask.test.ts). `follow(threadId)` starts streaming the thread into the window and
// resolves once the daemon has subscribed it.

import type { ContextRef, Invoke, Sent } from '@/lib/api'

/**
 * Start a new thread with `text` so its first answer streams from the first delta: create the
 * thread, follow it, then send. Returns the `send_message` result.
 */
export async function startThread(
  text: string,
  model: string | null,
  invoke: Invoke,
  follow: (threadId: string) => Promise<void>,
  extras: { toolHint?: string | null; contextRefs?: ContextRef[]; projectId?: string | null; workspaceId?: string | null } = {},
): Promise<Sent> {
  const thread = await invoke('create_thread', { text })
  // the composer's project applies before the first message (its prompt carries the project);
  // the workspace project first: linking it clears the outcome
  if (extras.workspaceId) await invoke('set_thread_workspace', { threadId: thread.id, workspaceId: extras.workspaceId })
  if (extras.projectId) await invoke('set_thread_project', { threadId: thread.id, projectId: extras.projectId })
  await follow(thread.id)
  if (extras.toolHint || extras.contextRefs?.length) {
    return invoke('send_message', {
      threadId: thread.id,
      text,
      model,
      toolHint: extras.toolHint ?? null,
      contextRefs: extras.contextRefs ?? [],
    })
  }
  return invoke('send_message', { threadId: thread.id, text, model })
}

/**
 * Send `text` as a new thread with the default model. Without a default model nothing is sent
 * (spec: First-run default model): returns `{ needsModel: true }`.
 */
export async function quickSend(
  text: string,
  invoke: Invoke,
  follow: (threadId: string) => Promise<void> = async () => {},
): Promise<{ needsModel: true; sent?: undefined } | { needsModel?: undefined; sent: Sent }> {
  const settings = await invoke('get_settings')
  if (!settings?.default_model) return { needsModel: true }
  return { sent: await startThread(text, null, invoke, follow) }
}
