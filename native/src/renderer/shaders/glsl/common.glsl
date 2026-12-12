// Shared by the vertex stages that read a cell out of a record.
//
// The grid row is stored as a 16-bit two's complement value, because the
// frame's rows are signed: the overscan row above the viewport is -1. The
// record carries it as an unsigned short, so a negative row arrives as the top
// half of the range and is put back here.
//
// One copy, because two copies of an off-by-one-row are two different pictures:
// a background drawn one row below its glyph is the bug this function exists to
// make impossible.
int drosh_grid_row(uint stored) {
    return int(stored) > 32767 ? int(stored) - 65536 : int(stored);
}
