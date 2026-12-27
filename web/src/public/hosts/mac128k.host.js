// Starter Classic 128K/512K Macintosh host bundle for tiny-languages (.tape)
// Load via "Load host…" in the web UI, then Run or Debug wave15.tape!

let ticks = 0;

export default {
  name: 'mac-128k-trace',
  description: 'Starter Classic Mac 128K Toolbox host bundle (traces Toolbox traps)',

  init(ctx) {
    ticks = 0;
    ctx.print('[host: mac-128k-trace initialized]\n');
  },

  functions: {
    Mac_InitFonts(ctx) {
      ctx.print('[Mac_InitFonts]\n');
      return 0;
    },
    Mac_TextFont(ctx) {
      ctx.print('[Mac_TextFont]\n');
      return 0;
    },
    Mac_TextSize(ctx) {
      ctx.print('[Mac_TextSize]\n');
      return 0;
    },
    Mac_InitCursor(ctx) {
      ctx.print('[Mac_InitCursor]\n');
      return 0;
    },
    Mac_HideCursor(ctx) {
      ctx.print('[Mac_HideCursor]\n');
      return 0;
    },
    Mac_ShowCursor(ctx) {
      ctx.print('[Mac_ShowCursor]\n');
      return 0;
    },
    Mac_TickCount() {
      ticks += 2;
      return ticks;
    },
    Mac_Random() {
      return ((Math.random() * 65536) | 0) - 32768;
    },
    Mac_Button() {
      return 0;
    },
    Mac_GetMouse(ctx, ptAddr) {
      if (ptAddr) {
        ctx.write_i16(ptAddr, 171);     // v (y)
        ctx.write_i16(ptAddr + 2, 256); // h (x)
      }
      return 0;
    },
    Mac_MoveTo() {
      return 0;
    },
    Mac_KillIO_Sys() {
      return 0;
    },
    Mac_Write_Sys() {
      return 0;
    },
    // Softworks C runtime helpers (so Wave 15 init_sound_waveforms & open can advance!)
    softworks_open(ctx, namePtr) {
      const name = namePtr ? ctx.read_cstring(namePtr) : '';
      ctx.print(`[softworks_open("${name}")]\n`);
      return 3;
    },
    softworks_mul16(_ctx, a = 0, b = 0) {
      return (a * b) | 0;
    },
  },
};
