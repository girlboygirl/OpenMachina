// Mirrors mk3_protocol::DISPLAY_WIDTH / DISPLAY_HEIGHT. The shell mirrors must
// use the same buffer size the MK3 expects so previews reflect device output.
export const DISPLAY_WIDTH = 480;
export const DISPLAY_HEIGHT = 272;
export const DISPLAY_FRAME_BYTES = DISPLAY_WIDTH * DISPLAY_HEIGHT * 4;
export const DISPLAY_PAIR_BYTES = DISPLAY_FRAME_BYTES * 2;
