# Donations & Shops / Patreon (gatilhos)

Eventos de membros do Patreon enviados ao servidor HTTP do Streamerz: seguidas e apoios criados, mudados ou removidos.

## Patreon Follow Created

- Classe: gatilho
- Código: 8001
- Tipo: PatreonFollowCreated
- Categoria: Donations & Shops/Patreon
- Requisitos: o servidor HTTP rodando (desligado por padrão, porta 7474) e o webhook do Patreon enviado para ele

Dispara quando alguém segue a página do Patreon.

### Campos

Nenhum.

### Argumentos

- `user`: o nome completo do membro, ou `name`, ou `Anonymous` quando nenhum é enviado.
- `fullName`: o mesmo que `user`.
- `amountCents`: o valor do apoio em centavos. `0` quando falta.
- `tier`: o nome do nível. Vazio quando falta.

### Quando

Quando o Patreon envia `members:follow:create`, ou um nome de evento que nenhum dos outros gatilhos do Patreon reconhece.

### Observações

- O Streamerz lê o nome do evento de uma chave `event`, ou então de `type`. Um conteúdo sem nenhuma conta como apoio criado.
- Como qualquer nome de evento desconhecido cai aqui, confira o nome do evento se você depende deste gatilho.
- O Streamerz ainda não verifica o segredo de webhook do Patreon. O webhook aceita qualquer POST nessa rota.

## Patreon Follow Deleted

- Classe: gatilho
- Código: 8002
- Tipo: PatreonFollowDeleted
- Categoria: Donations & Shops/Patreon
- Requisitos: o servidor HTTP rodando (desligado por padrão, porta 7474) e o webhook do Patreon enviado para ele

Dispara quando alguém deixa de seguir a página do Patreon.

### Campos

Nenhum.

### Argumentos

Os mesmos de Patreon Follow Created.

### Quando

Quando o Patreon envia `members:follow:delete` ou `FollowDeleted`.

### Observações

- O Streamerz ainda não verifica o segredo de webhook do Patreon. O webhook aceita qualquer POST nessa rota.

## Patreon Pledge Created

- Classe: gatilho
- Código: 8003
- Tipo: PatreonPledgeCreated
- Categoria: Donations & Shops/Patreon
- Requisitos: o servidor HTTP rodando (desligado por padrão, porta 7474) e o webhook do Patreon enviado para ele

Dispara quando um novo apoio é feito.

### Campos

Nenhum.

### Argumentos

Os mesmos de Patreon Follow Created.

### Quando

Quando o Patreon envia `pledges:create`, `members:pledge:create` ou `PledgeCreated`. Também quando o conteúdo não tem nome de evento.

### Observações

- O Streamerz ainda não verifica o segredo de webhook do Patreon. O webhook aceita qualquer POST nessa rota.

## Patreon Pledge Updated

- Classe: gatilho
- Código: 8004
- Tipo: PatreonPledgeUpdated
- Categoria: Donations & Shops/Patreon
- Requisitos: o servidor HTTP rodando (desligado por padrão, porta 7474) e o webhook do Patreon enviado para ele

Dispara quando um apoio muda, como um novo valor ou nível.

### Campos

Nenhum.

### Argumentos

Os mesmos de Patreon Follow Created.

### Quando

Quando o Patreon envia `pledges:update`, `members:pledge:update` ou `PledgeUpdated`.

### Observações

- O Streamerz ainda não verifica o segredo de webhook do Patreon. O webhook aceita qualquer POST nessa rota.

## Patreon Pledge Deleted

- Classe: gatilho
- Código: 8005
- Tipo: PatreonPledgeDeleted
- Categoria: Donations & Shops/Patreon
- Requisitos: o servidor HTTP rodando (desligado por padrão, porta 7474) e o webhook do Patreon enviado para ele

Dispara quando um apoio é cancelado.

### Campos

Nenhum.

### Argumentos

Os mesmos de Patreon Follow Created.

### Quando

Quando o Patreon envia `pledges:delete`, `members:pledge:delete` ou `PledgeDeleted`.

### Observações

- O Streamerz ainda não verifica o segredo de webhook do Patreon. O webhook aceita qualquer POST nessa rota.
