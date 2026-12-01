// `listen`/`onDragDropEvent` do Tauri devolvem a função de desligar o
// ouvinte só quando a Promise resolve. Se a limpeza do useEffect rodar
// antes disso (o React.StrictMode faz exatamente isso: monta, desmonta e
// monta de novo), o primeiro ouvinte nunca era desligado e cada evento era
// tratado duas vezes. Sintoma visível: dois .zip a cada compactação.
//
// Este helper devolve uma limpeza síncrona que desliga o ouvinte em
// qualquer ordem: na hora, se a Promise já resolveu, ou assim que ela
// resolver, se a limpeza veio antes.
export function disposable(registration: Promise<() => void>): () => void {
  let disposed = false;
  let unlisten: (() => void) | undefined;

  registration.then((fn) => {
    if (disposed) fn();
    else unlisten = fn;
  });

  return () => {
    disposed = true;
    unlisten?.();
  };
}
