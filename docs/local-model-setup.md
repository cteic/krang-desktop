# Use a downloaded model in the native Local pane

The **Local** text pane talks to Ollama's native `/api/chat` endpoint. Point it at Ollama, not at a `llama-server` endpoint that only offers `/v1`.

## Import one GGUF you already have

1. Start Ollama on this Mac. If you want local-only inference, [disable Ollama's cloud features](https://docs.ollama.com/faq#how-do-i-disable-ollamas-cloud-features) and restart Ollama. A loopback address does not stop Ollama from relaying a cloud-model request.
2. In your downloads folder, create a file named `Modelfile.qwen` with one line: `FROM ./Qwen3.5-9B-Q4_K_M.gguf`.
3. Run this from that folder. [Ollama GGUF import instructions](https://docs.ollama.com/import#importing-a-gguf-model)

   ```sh
   OLLAMA_HOST=127.0.0.1:11434 ollama create krang-qwen-local -f Modelfile.qwen
   OLLAMA_HOST=127.0.0.1:11434 ollama list
   ```

4. Start the native app with the installed tag. From the repo root:

   ```sh
   OLLAMA_HOST=127.0.0.1:11434 KRANG_LOCAL_MODEL=krang-qwen-local:latest cargo run --locked
   ```

5. Add a **Local** pane. Test with a harmless prompt first. Repeat the import with the DeepSeek GGUF and a separate tag if you want to compare the two. Change `KRANG_LOCAL_MODEL` and restart the app to choose that tag.

## If it does not answer

| What Krang reports | What to check |
| --- | --- |
| Cannot reach Ollama | Ollama is running at the address shown. |
| Cannot find the model | Run `ollama list` against that Ollama host. Match the installed tag in `KRANG_LOCAL_MODEL`. |
| No Ollama chat endpoint | `OLLAMA_HOST` must point at Ollama. `llama-server` and other `/v1`-only servers do not provide `/api/chat`. |

The Local pane does not fall back to a hosted model. It does not have coding tools. **Qwen Code** is a separate pane; it uses Ollama's [OpenAI-compatible endpoint](https://docs.ollama.com/api/openai-compatibility) and selects its tag through `KRANG_QWEN_MODEL`. A GGUF that chats in the Local pane may still need a separate tool-use check in Qwen Code.

### Choose an installed model in the Local pane

Click **Refresh models** in a Local pane. Krang asks the Ollama at `OLLAMA_HOST` for its installed tags (`/api/tags`) and lists them. The model button shows the current tag. Click it between replies to cycle through those tags and the default set by `KRANG_LOCAL_MODEL`. It changes the model for the next turn without resetting the conversation.

Until you refresh, the list comes from `KRANG_LOCAL_MODELS`, a comma-separated list of tags. Krang checks only when you click; it never installs or imports a model.

| What the pane says | What it means |
| --- | --- |
| Cannot reach Ollama | Nothing answered at that address. The list stays as it was. |
| Ollama has no models installed | Ollama answered with an empty list. Pull or import a model, then refresh. |
| A tag is no longer installed | The chat keeps that tag until you choose another. Krang never switches a chat to a different model without telling you. |

In an ordinary chat, choosing a tag is not an egress policy: a hosted tag sends what you type to its host.

### Chats that stay on this Mac

A chat opened on a sensitive issue uses only models on this Mac. A model counts as one when all of these hold. Anything the app cannot read is a no.

| Check | Example of a no | When |
| --- | --- | --- |
| The address is on this machine | `OLLAMA_HOST=models.example.com:11434` | When an agent is picked, and at each message |
| The tag is not a cloud name | `gpt-oss:120b-cloud`, `glm-4.6:cloud` | When a model is picked, and at each message |
| Ollama's list (`/api/tags`) has the tag and names no remote host for it | A model made with `FROM gpt-oss:120b-cloud` under a plain name | At each message, before it is sent |
| The project has no settings of its own for the agent | `.qwen/settings.json` or `opencode.json` in the repository | At each message, for Qwen Code and OpenCode |

The pane says why a model or an agent is refused, and nothing is sent. The same checks cover Local, Qwen Code and OpenCode. A server that is not Ollama, such as `llama-server`, has no `/api/tags`, so these chats cannot use it.
