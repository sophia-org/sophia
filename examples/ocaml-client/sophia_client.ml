(* A Sophia client written from docs/ and protocol/ alone, with no SDK (t426).

   Step 1: read files from the WM inspection service, which needs no launch
   authentication. docs/sophia-9p-profile.md gives the dialect and
   references/diod-9p2000L-protocol.md the message layouts.

     ocamlfind ocamlopt -package unix -linkpkg sophia_client.ml -o sophia_client
     ./sophia_client api status          # inside a session with inspection

   Nothing in Sophia's build, checks or release depends on this program. *)

let msize = 65536
let nofid = 0xFFFFFFFF
let notag = 0xFFFF

(* 9P2000.L message types used here. *)
let rlerror = 7
and tlopen = 12
and tversion = 100
and tattach = 104
and twalk = 110
and tread = 116
and tclunk = 120

exception Refused of string * int (* request, errno from Rlerror *)

let u16 b v = Buffer.add_uint16_le b v
let u32 b v = Buffer.add_int32_le b (Int32.of_int v)
let u64 b v = Buffer.add_int64_le b (Int64.of_int v)

let str b s =
  u16 b (String.length s);
  Buffer.add_string b s

let rec write_all fd bytes off len =
  if len > 0 then begin
    let n = Unix.write fd bytes off len in
    write_all fd bytes (off + n) (len - n)
  end

let read_exact fd len =
  let bytes = Bytes.create len in
  let rec go off =
    if off < len then begin
      let n = Unix.read fd bytes off (len - off) in
      if n = 0 then failwith "the service closed the connection";
      go (off + n)
    end
  in
  go 0;
  bytes

(* One request, one reply: this client never has two requests in flight. *)
let call fd name kind tag body =
  let b = Buffer.create 64 in
  u32 b (7 + Buffer.length body);
  Buffer.add_uint8 b kind;
  u16 b tag;
  Buffer.add_buffer b body;
  write_all fd (Buffer.to_bytes b) 0 (Buffer.length b);
  let size = Int32.to_int (Bytes.get_int32_le (read_exact fd 4) 0) in
  if size < 7 || size > msize then failwith (name ^ ": reply size out of range");
  let reply = read_exact fd (size - 4) in
  let got = Bytes.get_uint8 reply 0 in
  if Bytes.get_uint16_le reply 1 <> tag then failwith (name ^ ": reply tag differs");
  let payload = Bytes.sub reply 3 (size - 7) in
  if got = rlerror then
    raise (Refused (name, Int32.to_int (Bytes.get_int32_le payload 0)));
  if got <> kind + 1 then failwith (Printf.sprintf "%s: reply type %d" name got);
  payload

let body fill =
  let b = Buffer.create 32 in
  fill b;
  b

let connect path =
  let fd = Unix.socket Unix.PF_UNIX Unix.SOCK_STREAM 0 in
  Unix.connect fd (Unix.ADDR_UNIX path);
  let reply =
    call fd "version" tversion notag (body (fun b -> u32 b msize; str b "9P2000.L"))
  in
  let n = Bytes.get_uint16_le reply 4 in
  if Bytes.sub_string reply 6 n <> "9P2000.L" then failwith "the service speaks another dialect";
  ignore
    (call fd "attach" tattach 1
       (body (fun b -> u32 b 0; u32 b nofid; str b ""; str b ""; u32 b nofid)));
  fd

(* Reads the whole of one file in the export's root. *)
let read_file fd name =
  let fid = 1 in
  let walked =
    call fd "walk" twalk 1 (body (fun b -> u32 b 0; u32 b fid; u16 b 1; str b name))
  in
  if Bytes.get_uint16_le walked 0 <> 1 then failwith (name ^ ": not found");
  let out = Buffer.create 4096 in
  Fun.protect
    ~finally:(fun () -> ignore (call fd "clunk" tclunk 1 (body (fun b -> u32 b fid))))
    (fun () ->
      ignore (call fd "open" tlopen 1 (body (fun b -> u32 b fid; u32 b 0)));
      let rec go offset =
        let reply =
          call fd "read" tread 1
            (body (fun b -> u32 b fid; u64 b offset; u32 b (msize - 24)))
        in
        let count = Int32.to_int (Bytes.get_int32_le reply 0) in
        if count > 0 then begin
          Buffer.add_subbytes out reply 4 count;
          go (offset + count)
        end
      in
      go 0);
  Buffer.contents out

let () =
  let names = List.tl (Array.to_list Sys.argv) in
  if names = [] then (prerr_endline "usage: sophia_client FILE..."; exit 2);
  match Sys.getenv_opt "SOPHIA_WM_INSPECT_SOCKET" with
  | None ->
      prerr_endline "SOPHIA_WM_INSPECT_SOCKET is not set: run this inside a session with inspection";
      exit 2
  | Some path -> (
      try
        let fd = connect path in
        List.iter (fun name -> Printf.printf "== %s\n%s\n" name (read_file fd name)) names
      with
      | Refused (what, errno) ->
          Printf.eprintf "%s refused: errno %d\n" what errno;
          exit 1
      | Failure why | Unix.Unix_error (_, why, _) ->
          prerr_endline why;
          exit 1)
