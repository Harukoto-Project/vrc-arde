// VRChatのOSCに必要な分だけの読み書き
function readString(buffer, offset) {
  const end = buffer.indexOf(0, offset);
  return [buffer.toString("utf8", offset, end), (end + 4) & ~3];
}

function padded(text) {
  const bytes = Buffer.from(text, "utf8");
  return Buffer.concat([bytes, Buffer.alloc(4 - (bytes.length % 4))]);
}

export function* parseOsc(buffer) {
  if (buffer.toString("utf8", 0, 7) === "#bundle") {
    for (let offset = 16; offset < buffer.length; ) {
      const size = buffer.readInt32BE(offset);
      yield* parseOsc(buffer.subarray(offset + 4, offset + 4 + size));
      offset += 4 + size;
    }
    return;
  }
  const [address, typesAt] = readString(buffer, 0);
  const [types, argsAt] = readString(buffer, typesAt);
  const type = types[1];
  let value;
  if (type === "T" || type === "F") value = type === "T";
  else if (type === "i") value = buffer.readInt32BE(argsAt);
  else if (type === "f") value = buffer.readFloatBE(argsAt);
  else if (type === "s") value = readString(buffer, argsAt)[0];
  yield { address, value };
}

export function encodeInt(address, value) {
  const argument = Buffer.alloc(4);
  argument.writeInt32BE(value);
  return Buffer.concat([padded(address), padded(",i"), argument]);
}
