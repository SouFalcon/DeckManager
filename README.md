<p align="center"><img src="mark.png" width="72" alt="DeckManager"></p>

# DeckManager

**Ferramentas para arquivos e mídia no Windows, em um só aplicativo.**  
Open source · Rust · Windows x64 · Português, English, Español

[Baixar instalador leve para Windows · 8 MiB](https://deckmanager.erupsy.com/?web=1) · [Guia de contribuição](CONTRIBUTING.md) · [Relatar um problema](https://github.com/SouFalcon/DeckManager/issues) · [Licença](LICENSE)

O instalador leve baixa somente os componentes das ferramentas selecionadas. Confira o tamanho antes de instalar e altere a seleção depois em **Configurações → Ferramentas**. Para instalar sem internet, use o [instalador completo](https://deckmanager.erupsy.com/). Os editores ArtCraft precisam de conexão.

![Interface do DeckManager](DeckManager.png)

## Escolha um fluxo de trabalho

| Quero… | Ferramenta |
| --- | --- |
| Criar um ZIP separado por pasta ou dividir um pacote | Compactar e Extrair |
| Converter arquivos ou conferir codecs e resolução | Converter e Media Inspector |
| Reproduzir vídeos e músicas locais em fila | Player com controles nativos e atalho para VLC |
| Converter vídeos para MP4, MKV ou WebM | HandBrake com motor integrado ao componente opcional desde a 1.4.23 |
| Ampliar uma foto ou comparar o resultado em 1× | Upscayl |
| Trabalhar com PDFs ou cópias de projetos do Premiere | PDF Tools e Premiere Downgrader |
| Proteger arquivos e gerenciar credenciais | Criptografia, gerador de senhas e cofre local |
| Verificar arquivos e consultar hashes | ClamAV e links opcionais para o VirusTotal |

O site oferece o instalador da versão estável. A versão do código em desenvolvimento pode ser mais recente. O player depende dos codecs disponíveis no Windows. YouTube e Spotify abrem em seus sites oficiais. Use downloads apenas quando tiver permissão.

## Compilar no Windows

Instale Rust estável com o alvo MSVC x64, Visual Studio Build Tools com C++ e Windows SDK, e Microsoft Edge WebView2 Runtime. Em um terminal no diretório do projeto, execute

```powershell
cargo build --locked --release --bin deckmanager
cargo test --locked --release --bin deckmanager media::tests::ranges
.\target\release\deckmanager.exe
```

O núcleo inclui a interface e o player. Recursos adicionais dependem de executáveis e modelos externos. Consulte [BUILD.md](BUILD.md) e [THIRD_PARTY.md](THIRD_PARTY.md). O repositório contém o código do aplicativo e instalador. O painel privado e os arquivos de usuários ficam fora dele.

## Atualizações do Windows

A partir da versão 1.4.18, o DeckManager consulta o [manifesto da versão estável](https://github.com/SouFalcon/DeckManager/releases/latest/download/latest.json). Ao aceitar a atualização, o app baixa o núcleo assinado de 8 MiB da versão verificada. Para instalar manualmente, use o arquivo **Setup.exe** em [Releases](https://github.com/SouFalcon/DeckManager/releases). A prévia de código não atualiza instalações.

O [fluxo de publicação](https://github.com/SouFalcon/DeckManager/actions/workflows/painel.yml) consulta a fila do site a cada 15 minutos. Ele verifica a assinatura e o SHA-256 do instalador, valida o núcleo e confere os arquivos no GitHub antes de publicar. A chave de assinatura permanece fora do repositório. O mantenedor deve enviar o código correspondente à branch principal antes de publicar o pacote no painel.

## English

DeckManager is a modular Windows desktop toolkit built in Rust. It handles batch archives, conversion, local media playback, image enhancement, PDFs and file checks. Choose optional tools during installation or later in Settings. See the [build guide](BUILD.md) for a source build.

## Licença

Copyright © 2026 SouFalcon e colaboradores. Software livre sob a [GNU GPL versão 3 ou posterior](LICENSE), sem garantia. Componentes externos têm licenças próprias.
