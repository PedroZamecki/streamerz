# Core / Commands (gatilhos)

Comandos de chat: um comando sendo usado e um comando recusado porque está em recarga.

## Command Triggered

- Classe: gatilho
- Código: 401
- Tipo: CommandTriggered
- Categoria: Core/Commands
- Requisitos: nada próprio (o chat em que o comando é digitado precisa estar conectado)

Inicia as ações dele quando alguém usa um comando de chat.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Comando | `commandId` | O comando que inicia as ações. |

### Argumentos

- `command`: o apelido que o usuário digitou.
- `commandId`, `commandName`: o comando.
- `commandSource`: a plataforma de onde veio a mensagem (`twitch`, `youtube`, `kick` ou `tiktok`).
- `commandType`: `message`, ou `whisper` para um sussurro.
- `msgId`: o ID da mensagem de chat.
- `counter`, `userCounter`: quantas vezes o comando foi usado, no total e por este usuário.
- `rawInput`, `rawInputEscaped`, `rawInputUrlEncoded`: o texto depois do comando.
- `input0`, `input1`...: cada palavra depois do comando, com `inputEscaped0` e `inputUrlEncoded0` (e assim por diante) nas formas escapada e codificada para URL.
- Os grupos da regex, para um comando que usa expressão regular.
- Os argumentos do próprio usuário no chat (`user`, `userName`, `userId`...).

### Quando

Quando uma mensagem de chat corresponde a um comando ativo, em uma plataforma que o comando ouve, e o usuário pode usá-lo. Mensagens da conta do bot são puladas, a menos que o comando diga o contrário. Um comando em recarga dispara Command Cooldown em vez deste.

### Observações

- Os tempos de recarga não valem para o streamer.

## Command Cooldown

- Classe: gatilho
- Código: 402
- Tipo: CommandCooldown
- Categoria: Core/Commands
- Requisitos: nada próprio (o chat em que o comando é digitado precisa estar conectado)

Inicia as ações dele quando alguém usa um comando que ainda está em recarga, então ele não roda.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Comando | `commandId` | O comando cuja recarga inicia as ações. |

### Argumentos

- `command`, `commandId`, `commandName`: o comando.
- `commandSource`, `commandType`, `msgId`: como em Command Triggered.
- `cooldownLeft`: os segundos que faltam da recarga mais longa, arredondados para cima.
- `globalCooldownLeft`: os segundos que faltam da recarga para todos.
- `userCooldownLeft`: os segundos que faltam da recarga deste usuário.
- Os argumentos do próprio usuário no chat (`user`, `userName`, `userId`...).

### Quando

Quando um usuário usa um comando ativo que ainda está na recarga global ou na do usuário. O comando não roda, e Command Triggered não dispara para essa mensagem.

### Observações

- O streamer não tem recarga, então isto nunca dispara para ele.
