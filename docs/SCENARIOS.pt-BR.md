# Cenários

Um cenário testa ações sem a janela do app, sem login e sem live: ele descreve algumas ações (e
comandos, globais ou qualquer outra configuração), depois passos que disparam gatilhos, enviam chat ou executam ações, e
então o que precisa resultar disso. Ele roda no motor real do Streamerz em uma fração de segundo. Nada é enviado
a lugar nenhum: o chat que sairia é guardado e comparado no lugar.

Como executar:

- `cargo test scenarios`: todo arquivo em `tests/scenarios` (a CI roda isso em cada pull request).
- `Streamerz --scenario my-tests.json` (ou uma pasta): pelo próprio app, nas suas ações. Ele mostra
  `ok` ou `FAIL` e o motivo de cada um, e sai com o número de falhas. Suas configurações nunca são
  tocadas: ele roda em uma cópia descartável.
- A ferramenta `run_scenario` do servidor MCP: o mesmo, passado direto, para um assistente que cria ações.

## O arquivo

Um cenário, ou uma lista deles:

```json
{
  "name": "a follow is thanked",
  "config": {"commands": [{"id": "c-hi", "command": "!hi"}]},
  "actions": [
    {"name": "thanks", "triggers": [{"type": 101}],
     "subActions": [{"type": 35001, "text": "thanks %user%"}]}
  ],
  "steps": [
    {"fire": 101, "args": {"user": "ana"}, "ran": 1},
    {"chat": {"platform": "kick", "user": "bo", "text": "!hi", "role": "moderator"}},
    {"run": "thanks", "args": {"user": "cy"}},
    {"wait": 500}
  ],
  "expect": {
    "chat": ["thanks ana", {"platform": "kick", "text": "thanks cy"}],
    "log": ["first this", "then this"],
    "notLog": ["never this"],
    "globals": {"follows": 3}
  }
}
```

- `actions`: como o Streamer.bot e o Streamerz as guardam. IDs, `enabled`, fila e os IDs de gatilhos e
  subações podem ser omitidos. A referência (`docs/reference`, ou a ferramenta `docs` do MCP) lista o código e
  os campos de cada gatilho e subação.
- `config`: qualquer configuração, por cima dos padrões: `commands`, `globals`, `timers`, `userGroups`...
  Um comando ouve todas as plataformas, a menos que diga `sources`.
- Passos:
  - `fire`: o código ou o nome de um gatilho, com `args` como a plataforma dele os enviaria.
  - `chat`: uma mensagem de chat (`platform`, `user`, `text`, `role`: viewer, subscriber, vip, moderator ou
    broadcaster), passada pelos comandos.
  - `run`: uma ação pelo nome ou ID, com `args`.
  - `wait`: quanto tempo deixar as ações rodarem antes do próximo passo, em milissegundos (padrão 120).
  - `ran`: em um passo `fire` ou `chat`, quantas ações precisam ter começado.
- `expect`:
  - `chat`: todas as mensagens enviadas, em ordem: o texto, ou os campos a comparar (`platform`, `text`, `bot`).
  - `log`: linhas que precisam aparecer no registro, nesta ordem (cada uma é um trecho de uma linha). Uma subação Log
    (tipo 1020) é o jeito fácil de uma ação dizer algo.
  - `notLog`: o que nunca pode aparecer.
  - `globals`: valores de globais no final (persistidas ou não); números são comparados como números.
