# Donations & Shops / Other Services (gatilhos)

Eventos de doação e loja do DonorDrive, TipeeeStream, TreatStream e Pally.gg. O DonorDrive é consultado pelo próprio Streamerz. Os outros chegam por webhook no servidor HTTP.

## Donor Drive Donation

- Classe: gatilho
- Código: 3001
- Tipo: DonorDriveDonation
- Categoria: Donations & Shops/Other Services
- Requisitos: um ID de participante do DonorDrive na página Doações, ou o servidor HTTP para webhooks

Inicia uma ação a cada nova doação para o participante do DonorDrive.

### Campos

Nenhum.

### Argumentos

- `donorIsAnonymous`: verdadeiro quando o doador não deu nome.
- `donorName`: o nome do doador, ou `Anonymous`.
- `donorAvatarUrl`: o avatar do doador.
- `recipientName`: para quem é a doação.
- `donorMessage`: a mensagem da doação.
- `donorAmount`: o valor doado.
- `profileName`, `profileTeamName`, `eventName`, `goal` e `raised`: o perfil do participante.
- `isTeam` e `isParticipant`: se o perfil é de um time ou de um participante.
- `donations`: as doações recentes do participante.
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Cada nova doação que o Streamerz encontra. O DonorDrive é consultado a cada 15 segundos.

### Observações

- A primeira consulta depois de abrir só registra as doações que já existem, então elas não disparam.
- Quando várias doações chegam juntas, a mais antiga dispara primeiro.

## Donor Drive Profile Updated

- Classe: gatilho
- Código: 3002
- Tipo: DonorDriveProfileUpdated
- Categoria: Donations & Shops/Other Services
- Requisitos: um ID de participante do DonorDrive na página Doações, ou o servidor HTTP para webhooks

Inicia uma ação quando o perfil do DonorDrive muda.

### Campos

Nenhum.

### Argumentos

- `name`, `teamName` e `eventName`: os nomes do perfil.
- `goal` e `raised`: a meta de arrecadação e o valor arrecadado.
- `donations`: as doações recentes do participante.
- `isTeam` e `isParticipant`: se o perfil é de um time ou de um participante.
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Quando o perfil muda no DonorDrive. Ele é consultado a cada 15 segundos.

### Observações

- A primeira consulta depois de abrir não dispara este gatilho.

## Donor Drive Incentive

- Classe: gatilho
- Código: 3003
- Tipo: DonorDriveIncentive
- Categoria: Donations & Shops/Other Services
- Requisitos: um ID de participante do DonorDrive na página Doações, ou o servidor HTTP para webhooks

Inicia uma ação a cada doação que resgata um incentivo.

### Campos

Nenhum.

### Argumentos

- Os mesmos argumentos de doador e perfil de Donor Drive Donation, menos `donations`.
- `isIncentive`: verdadeiro.
- `incentive.id`, `incentive.isActive`, `incentive.amount`, `incentive.description` e `incentive.image`: o incentivo.
- `incentive.quantity` e `incentive.quantityClaimed`: quantos o incentivo tem e quantos foram resgatados.
- `incentive.links.donate`: o link para doar para ele.
- `incentive.startDate` e `incentive.endDate`: quando ele vale.
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Cada nova doação com incentivo, logo depois do gatilho Donor Drive Donation dela.

## Tipeee Stream Donation

- Classe: gatilho
- Código: 10001
- Tipo: TipeeeStreamDonation
- Categoria: Donations & Shops/Other Services
- Requisitos: o servidor HTTP para webhooks

Inicia uma ação a cada doação que o TipeeeStream envia.

### Campos

Nenhum.

### Argumentos

- `user`: o nome do doador, ou `Anonymous`.
- `amount`: o valor doado.
- `currency`: a moeda, `EUR` quando nenhuma é enviada.
- `message`: a mensagem da doação.
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Cada conteúdo publicado em `/api/tipeeestream` no servidor HTTP.

### Observações

- O TipeeeStream envia eventos só por webhook. O Streamerz não abre conexão com ele.

## Treat Stream Treat

- Classe: gatilho
- Código: 11001
- Tipo: TreatStreamTreat
- Categoria: Donations & Shops/Other Services
- Requisitos: o servidor HTTP para webhooks

Inicia uma ação a cada mimo que o TreatStream envia.

### Campos

Nenhum.

### Argumentos

- `treat`: o nome do mimo.
- `user` e `sender`: o nome de quem enviou, ou `Anonymous`.
- `message`: a mensagem do mimo.
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Cada conteúdo publicado em `/api/treatstream` no servidor HTTP.

### Observações

- O TreatStream envia eventos só por webhook. O Streamerz não abre conexão com ele.

## Treat Stream Authenticated

- Classe: gatilho
- Código: 11002
- Tipo: TreatStreamAuthenticated
- Categoria: Donations & Shops/Other Services
- Requisitos: nada

Iniciaria uma ação quando o TreatStream faz login.

### Campos

Nenhum.

### Argumentos

Nenhum ainda.

### Quando

Ainda não. O Streamerz não dispara este gatilho.

### Observações

- O Streamerz ainda não dispara isto.

## Treat Stream Connected

- Classe: gatilho
- Código: 11003
- Tipo: TreatStreamConnected
- Categoria: Donations & Shops/Other Services
- Requisitos: nada

Iniciaria uma ação quando o TreatStream conecta.

### Campos

Nenhum.

### Argumentos

Nenhum ainda.

### Quando

Ainda não. O Streamerz não dispara este gatilho.

### Observações

- O Streamerz ainda não dispara isto.

## Treat Stream Disconnected

- Classe: gatilho
- Código: 11004
- Tipo: TreatStreamDisconnected
- Categoria: Donations & Shops/Other Services
- Requisitos: nada

Iniciaria uma ação quando o TreatStream desconecta.

### Campos

Nenhum.

### Argumentos

Nenhum ainda.

### Quando

Ainda não. O Streamerz não dispara este gatilho.

### Observações

- O Streamerz ainda não dispara isto.

## Pallygg Connected

- Classe: gatilho
- Código: 28001
- Tipo: PallyggConnected
- Categoria: Donations & Shops/Other Services
- Requisitos: o servidor HTTP para webhooks

Inicia uma ação quando o Pally.gg envia um evento de conexão.

### Campos

Nenhum.

### Argumentos

- Todos os campos do conteúdo, como foram enviados.
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Cada conteúdo publicado em `/api/pallygg` (ou `/api/pally`) no servidor HTTP com o tipo `connected`.

### Observações

- O Pally.gg envia eventos só por webhook. O Streamerz não abre conexão com ele.
- O tipo precisa ser exatamente `connected`. Outros valores contam como doações de campanha.

## Pallygg Disconnected

- Classe: gatilho
- Código: 28002
- Tipo: PallyggDisconnected
- Categoria: Donations & Shops/Other Services
- Requisitos: o servidor HTTP para webhooks

Inicia uma ação quando o Pally.gg envia um evento de desconexão.

### Campos

Nenhum.

### Argumentos

- Todos os campos do conteúdo, como foram enviados.
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Cada conteúdo publicado em `/api/pallygg` (ou `/api/pally`) no servidor HTTP com o tipo `disconnected`.

### Observações

- O tipo precisa ser exatamente `disconnected`. Outros valores contam como doações de campanha.

## Pallygg Campaign Tip

- Classe: gatilho
- Código: 28003
- Tipo: PallyggCampaignTip
- Categoria: Donations & Shops/Other Services
- Requisitos: o servidor HTTP para webhooks

Inicia uma ação a cada doação de campanha do Pally.gg.

### Campos

Nenhum.

### Argumentos

- Os nomes do Streamer.bot, da doação e da página da campanha: `tipId`, `tipDisplayName`, `tipMessage`,
  `tipNetAmount`, `tipGrossAmount`, `tipProcessingFee` e as formas `InCents` e `Formatted` (como o Pally
  as envia), `createdAt`, `campaignId`, `campaignTitle`, `campaignSlug`, `campaignUrl`.
- Os campos do próprio conteúdo também são mantidos.
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Cada conteúdo publicado em `/api/pallygg` (ou `/api/pally`) no servidor HTTP cujo tipo não é `connected` nem `disconnected`. Um conteúdo sem tipo conta como doação de campanha.
