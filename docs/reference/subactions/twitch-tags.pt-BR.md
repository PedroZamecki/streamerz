# Twitch / Tags (subações)

As tags do seu canal da Twitch. Mudá-las precisa do login do dono do canal, então um moderador não pode fazer isso no canal de outra pessoa.

## Clear Channel Tags

- Classe: subação
- Código: 251
- Tipo: Clear Channel Tags
- Categoria: Twitch/Tags
- Requisitos: um login na Twitch como dono do canal (o streamer)

Remove todas as tags do canal.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

## Set Channel Tags

- Classe: subação
- Código: 252
- Tipo: Set Channel Tags
- Categoria: Twitch/Tags
- Requisitos: um login na Twitch como dono do canal (o streamer)

Substitui as tags do canal pelas da lista.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Tags | `tags` | Uma lista de textos, um por linha no editor. |

### Argumentos

Nenhum valor definido.

### Observações


## Add Channel Tag

- Classe: subação
- Código: 253
- Tipo: Add Channel Tag
- Categoria: Twitch/Tags
- Requisitos: um login na Twitch como dono do canal (o streamer)

Adiciona uma tag ao canal. As atuais são lidas primeiro, então as outras ficam.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Tag | `tag` | A tag a adicionar. As variáveis são preenchidas primeiro. |

### Argumentos

Nenhum valor definido.

### Observações

- Uma tag que já existe (sem diferenciar maiúsculas) é tirada primeiro e adicionada de novo no fim.

## Remove Channel Tag

- Classe: subação
- Código: 254
- Tipo: Remove Channel Tag
- Categoria: Twitch/Tags
- Requisitos: um login na Twitch como dono do canal (o streamer)

Remove uma tag do canal. As outras ficam.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Tag | `tag` | A tag a remover. As variáveis são preenchidas primeiro. |

### Argumentos

Nenhum valor definido.

### Observações

- A tag é comparada sem diferenciar maiúsculas.
