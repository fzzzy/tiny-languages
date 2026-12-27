// Catch-all host bundle for tiny-languages (.tape)
// Logs every external FFI call (symbol + arguments) to both browser console.log
// and the REPL stdout stream, and returns 0.
// (Includes a call counter & Mac_Button/Mac_GetMouse click-to-quit option commented below
//  if you want the title menu loop to exit cleanly instead of waiting for a click!)

let callCount = 0;

export default {
  name: 'console-log-all',
  description: 'Catch-all host bundle: console.log() every external symbol and return 0',

  init(ctx) {
    callCount = 0;
    console.log('[host:console-log-all] initialized');
    ctx.print('[host: console-log-all initialized]\n');
  },

  functions: {},

  fallback(ctx, symbol, args) {
    callCount++;
    const argStr = args.join(', ');
    if (callCount <= 40) {
      console.log(`[ffi #${callCount}] ${symbol}(${argStr})`);
      ctx.print(`[ffi #${callCount}] ${symbol}(${argStr})\n`);
    } else if (callCount === 41) {
      console.log('[ffi] (further calls logged only to browser console...)');
      ctx.print('[ffi] (...suppressing REPL spam; see browser DevTools console)\n');
    } else {
      console.log(`[ffi #${callCount}] ${symbol}(${argStr})`);
    }
    return 0;
  },
};
