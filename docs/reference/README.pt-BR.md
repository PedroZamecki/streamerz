# Referência do Streamerz

Uma página para cada gatilho e subação que o Streamerz conhece, escrita a partir do que o próprio Streamerz faz. Ela vem
dentro do app: a Ajuda dos editores, os detalhes do seletor e as ferramentas `docs`, `docs_search` e `describe` do MCP a usam.
Um teste falha quando um gatilho ou subação não tem página, está indexado errado, está documentado duas vezes
ou não tem uma seção Campos ou Argumentos preenchida (e Quando, no caso de um gatilho).
Veja [Criar uma automação](../AUTOMATION.pt-BR.md) para filtros de presente, valores, durações e receitas editáveis.

- `subactions/`: o que uma ação faz, um arquivo por categoria (`twitch-chat.md`, `obs-studio-scenes.md`...).
- `triggers/`: o que inicia uma ação, um arquivo por categoria.

## Como uma página é escrita

Cada arquivo começa com `# Category (sub-actions)` ou `# Category (triggers)` e uma linha sobre do que a categoria
trata. Depois vem uma seção por item, neste formato:

```markdown
## Send Message

- Kind: sub-action
- Code: 10
- Type: Message
- Category: Twitch/Chat
- Needs: a Twitch login (the bot, else the broadcaster)

Sends a message to the Twitch chat. Variables like `%user%` in the text are filled in first.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Message | `text` | The text to send. |
| Send as bot | `useBot` | On: the bot account sends it. |

### Arguments

None set.

### Notes

- A message over 500 characters is cut by Twitch.
```

- `Kind` é `sub-action` ou `trigger`; `Code` é o código do tipo em `crates/streamerz-schema/src/types.rs`; `Type` é o nome dele lá.
- `Needs`: o login, papel, conexão ou app de que ele precisa (`nothing` quando não precisa de nada). Um moderador pode fazer
  algumas coisas no canal de outra pessoa, outras só o dono: diga o que a documentação da própria Twitch ou Kick diz, e que a plataforma tem a última palavra.
- Em um gatilho, `### Arguments` lista o que as ações iniciadas por ele recebem (`user`, `message`...), e uma seção `### When`
  diz exatamente quando ele dispara.
- Em uma subação, `### Arguments` lista o que ela acrescenta para as subações seguintes, ou "None set.".
- Texto simples, frases curtas, como uma pessoa escreveria. Sem travessões. Nada que não seja verdade sobre o
  Streamerz: quando algo ainda não está pronto, diga isso claramente em Notes.
