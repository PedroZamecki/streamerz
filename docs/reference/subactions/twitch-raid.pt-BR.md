# Twitch / Raid (subações)

Raids do seu canal da Twitch para outro. As duas precisam do login do dono do canal.

## Start Raid

- Classe: subação
- Código: 500
- Tipo: Start Raid
- Categoria: Twitch/Raid
- Requisitos: um login na Twitch como dono do canal (o streamer)

Começa uma raid para outro canal.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login do canal que vai receber a raid. As variáveis são preenchidas primeiro. |

### Argumentos

Acrescenta `startRaidSuccess`: verdadeiro quando a Twitch aceitou a raid, falso quando não.

## Cancel Raid

- Classe: subação
- Código: 501
- Tipo: Cancel Raid
- Categoria: Twitch/Raid
- Requisitos: um login na Twitch como dono do canal (o streamer)

Cancela a raid iniciada.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Se a Twitch recusa a chamada, o erro é registrado.
