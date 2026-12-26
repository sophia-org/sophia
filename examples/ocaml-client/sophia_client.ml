(* A Sophia client written from docs/ and protocol/ alone, with no SDK (t426).

   Step 1: read files from the WM inspection service, which needs no launch
   authentication. docs/sophia-9p-profile.md gives the dialect and
   references/diod-9p2000L-protocol.md the message layouts.

   Step 3: act as a bar that shows pixels, following "A worked bar" in
   docs/building-on-sophia.md. Record layouts are those of
   protocol/sophia-shell-files-v1.kdl and protocol/sophia-owned-ring-v1.kdl.

     ocamlfind ocamlopt -package unix -linkpkg sophia_stubs.c sophia_client.ml -o sophia_client
     ./sophia_client api status          # inside a session with inspection
     shell_content_conformance_host $PWD/sophia_client    # the bar

   Nothing in Sophia's build, checks or release depends on this program. *)

let msize = 65536
let nofid = 0xFFFFFFFF
let notag = 0xFFFF

(* 9P2000.L message types used here. *)
let rlerror = 7
and tlopen = 12
and tversion = 100
and tauth = 102
and tattach = 104
and twalk = 110
and tread = 116
and twrite = 118
and tclunk = 120

exception Refused of string * int (* request, errno from Rlerror *)

external ring_fd : int -> Unix.file_descr = "sophia_ring_fd"
external send_fd : Unix.file_descr -> Bytes.t -> Unix.file_descr -> unit = "sophia_send_fd"

let u16 b v = Buffer.add_uint16_le b v
let u32 b v = Buffer.add_int32_le b (Int32.of_int v)
let u64 b v = Buffer.add_int64_le b (Int64.of_int v)
let id b v = Buffer.add_int64_le b v (* an identity Sophia chose: copied, never computed *)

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

let dial path =
  let fd = Unix.socket Unix.PF_UNIX Unix.SOCK_STREAM 0 in
  Unix.connect fd (Unix.ADDR_UNIX path);
  let reply =
    call fd "version" tversion notag (body (fun b -> u32 b msize; str b "9P2000.L"))
  in
  let n = Bytes.get_uint16_le reply 4 in
  if Bytes.sub_string reply 6 n <> "9P2000.L" then failwith "the service speaks another dialect";
  fd

let attach fd afid uname aname =
  ignore
    (call fd "attach" tattach 1
       (body (fun b -> u32 b 0; u32 b afid; str b uname; str b aname; u32 b nofid)))

let next_fid = ref 1

(* A fresh fid for one file in the export's root, opened with `mode`. *)
let open_file fd name mode =
  incr next_fid;
  let fid = !next_fid in
  let walked =
    call fd name twalk 1 (body (fun b -> u32 b 0; u32 b fid; u16 b 1; str b name))
  in
  if Bytes.get_uint16_le walked 0 <> 1 then failwith (name ^ ": not found");
  ignore (call fd name tlopen 1 (body (fun b -> u32 b fid; u32 b mode)));
  fid

let clunk fd fid = ignore (call fd "clunk" tclunk 1 (body (fun b -> u32 b fid)))

let read_at fd name fid offset count =
  let reply = call fd name tread 1 (body (fun b -> u32 b fid; u64 b offset; u32 b count)) in
  Bytes.sub reply 4 (Int32.to_int (Bytes.get_int32_le reply 0))

(* Reads the whole of one file in the export's root. *)
let read_file fd name =
  let fid = open_file fd name 0 in
  let out = Buffer.create 4096 in
  Fun.protect
    ~finally:(fun () -> clunk fd fid)
    (fun () ->
      let rec go offset =
        let part = read_at fd name fid offset (msize - 24) in
        if Bytes.length part > 0 then begin
          Buffer.add_bytes out part;
          go (offset + Bytes.length part)
        end
      in
      go 0);
  Buffer.contents out

(* One whole record at offset zero. EAGAIN (11) transferred nothing: retry. *)
let rec write_record ?(tries = 400) fd name fid record =
  let request =
    body (fun b -> u32 b fid; u64 b 0; u32 b (Buffer.length record); Buffer.add_buffer b record)
  in
  match call fd name twrite 1 request with
  | _ -> ()
  | exception Refused (_, 11) when tries > 0 ->
      Unix.sleepf 0.005;
      write_record ~tries:(tries - 1) fd name fid record

(* The bar. Each step is a row of "A worked bar". *)
let content_proof path =
  let say fmt = Printf.eprintf ("ocaml-bar: " ^^ fmt ^^ "\n%!") in
  let g64 = Bytes.get_int64_le and g32 r o = Int32.to_int (Bytes.get_int32_le r o) in
  let fd = dial path in

  (* 1. Tauth, the afid conversation, Tattach with the afid, read api. *)
  let afid = 1 in
  ignore (call fd "auth" tauth 1 (body (fun b -> u32 b afid; str b "shell"; str b "bar"; u32 b nofid)));
  (* A session child reads the 40-byte challenge at afid offset 0, relays it
     over SOPHIA_LAUNCH_AUTH_FD and reads the status at offset 40. That relay
     is not implemented here. The conformance host supplies the verdict itself:
     it answers both afid reads EACCES and admits the attach. *)
  (match read_at fd "afid challenge" afid 0 40 with
  | _ -> failwith "launch relay is not implemented: this client runs only under the conformance host"
  | exception Refused (_, 13) -> ());
  attach fd afid "shell" "bar";
  let api = String.trim (read_file fd "api") in
  say "%s" api;
  let epoch =
    match List.find_map (fun w -> Scanf.sscanf_opt w "epoch=%Lu" Fun.id) (String.split_on_char ' ' api) with
    | Some e -> e
    | None -> failwith "api names no epoch"
  in

  (* 2. Events. Reads are whole-file byte offsets; a read at the tail waits.
     Every record starts with its length, so ring records need no other framing. *)
  let events = open_file fd "events" 0 and ack = open_file fd "ack" 1 in
  let offset = ref 0 and unread = Buffer.create 4096 and inbox = ref [] in
  let next_event () =
    let whole () =
      Buffer.length unread >= 8
      && Buffer.length unread >= Int32.to_int (Bytes.get_int32_le (Buffer.to_bytes unread) 0)
    in
    while not (whole ()) do
      let part = read_at fd "events" events !offset (msize - 24) in
      offset := !offset + Bytes.length part;
      Buffer.add_bytes unread part
    done;
    let all = Buffer.to_bytes unread in
    let size = g32 all 0 in
    let r = Bytes.sub all 0 size in
    Buffer.clear unread;
    Buffer.add_subbytes unread all size (Bytes.length all - size);
    (* Ring events carry their own magic and keep their sequence elsewhere. *)
    let ring = Bytes.get_int32_le r 4 = 0x31453444l in
    let kind = if ring then 0x10000 + Int64.to_int (g64 r 8) else Bytes.get_uint16_le r 6 in
    write_record fd "ack" ack (body (fun b -> id b epoch; id b (g64 r (if ring then 56 else 24))));
    (kind, r)
  in
  (* The first record of `kind` that `fits`; others wait in the inbox. *)
  let wait ?(fits = fun _ -> true) kind =
    let rec go () =
      match List.partition (fun (k, r) -> k = kind && fits r) !inbox with
      | (_, r) :: again, rest ->
          inbox := rest @ again;
          r
      | [], _ ->
          let k, r = next_event () in
          if k = 17 then failwith (Printf.sprintf "Refused, reason %d" (Bytes.get_uint16_le r 32));
          inbox := !inbox @ [ (k, r) ];
          go ()
    in
    go ()
  in

  (* Records: stage in `transaction`, then `submit`. Success is custody only. *)
  let submit_file = open_file fd "submit" 1 and submission = ref 0 and transaction = ref 0 in
  let submit kind fill =
    incr submission;
    incr transaction;
    let payload = body fill in
    let total = 32 + Buffer.length payload in
    let record =
      body (fun b ->
          u32 b total; u16 b 1; u16 b kind; id b epoch; u64 b !submission; u64 b 0;
          Buffer.add_buffer b payload)
    in
    let staged = open_file fd "transaction" 2 in
    write_record fd "transaction" staged record;
    write_record fd "submit" submit_file (body (fun b -> id b epoch; u64 b !submission; u32 b total; u32 b 0));
    clunk fd staged;
    ignore (wait 18 ~fits:(fun r -> Int64.to_int (g64 r 32) = !submission))
  in

  (* 3. Negotiate exactly revision 10 with bits 0, 7 and 15. *)
  submit 256 (fun b -> u16 b 10; u16 b 10; u32 b 0; u64 b 0x8081);
  let negotiated = wait 16 in
  say "Negotiated revision=%d capabilities=%#Lx" (Bytes.get_uint16_le negotiated 32) (g64 negotiated 44);

  (* 4. The grant: limits, and the outputs object once it is announced. *)
  let limits = Bytes.of_string (read_file fd "limits") in
  let grant = g64 limits 40 and max_resource = Int64.to_int (g64 limits 56) in
  ignore (wait 19 ~fits:(fun r -> Bytes.get_uint16_le r 32 = 2));
  let outputs = Bytes.of_string (read_file fd "outputs") in
  if g32 outputs 64 < 1 then failwith "no output";
  let facts = g64 outputs 56 and output = g64 outputs 72 and output_generation = g64 outputs 80 in
  say "limits max_resource_bytes=%d; output %Lu is %dx%d" max_resource output (g32 outputs 88) (g32 outputs 92);

  (* 5. Image channel: a SEQPACKET socket beside the 9P one. Hello, then the ring. *)
  let discovery =
    List.filter_map
      (fun line -> match String.index_opt line '=' with
        | Some i -> Some (String.sub line 0 i, String.sub line (i + 1) (String.length line - i - 1))
        | None -> None)
      (String.split_on_char '\n' (read_file fd "image-channel"))
  in
  let found key = Int64.of_string ("0u" ^ List.assoc key discovery) in
  let channel = found "channel_generation" and topology = found "formats_generation" in
  let image = Unix.socket Unix.PF_UNIX Unix.SOCK_SEQPACKET 0 in
  Unix.connect image (Unix.ADDR_UNIX (Filename.concat (Filename.dirname path) (List.assoc "endpoint" discovery)));
  let hello = body (fun b -> u32 b 40; u16 b 1; u16 b 1; u16 b 1; u16 b 0; u32 b 0; id b epoch; id b channel; u64 b 0) in
  write_all image (Buffer.to_bytes hello) 0 40;
  say "ChannelReady granted_source_kinds=%d" (g32 (wait 0x7003) 40);
  let ring = open_file fd "owned-ring-v1" 1 in
  let capacity = max_resource land lnot 3 in
  let extent = 4096 + ((capacity + 4095) land lnot 4095) in
  let ring_words magic kind rest =
    body (fun b ->
        u32 b (16 + 8 * (3 + List.length rest)); u32 b magic; u64 b kind;
        id b epoch; id b grant; id b channel; List.iter (id b) rest)
  in
  let registration = [ 1L; 1L; 1L; Int64.of_int capacity ] (* ring id, ring generation, slots, capacity *) in
  write_record fd "register" ring (ring_words 0x31433444 1 registration);
  ignore (wait 0x10001);
  let memory = ring_fd extent in
  send_fd image (Buffer.to_bytes (ring_words 0x31463444 1 registration)) memory;
  ignore (wait 0x10002);
  say "RingAdmitted, descriptor sent, RingReady: one slot of %d bytes" capacity;

  (* 6. Space on one edge of the output. Edge 1 is assumed to be the top. *)
  let thickness = min 32 (g32 limits 224) in
  submit 257 (fun b ->
      u64 b !transaction; id b epoch; id b grant; id b output; id b output_generation;
      u64 b 1; u16 b 1; u16 b 1; u16 b 1; u16 b 0;
      List.iter (u64 b) [ 0; 0; 0; 0; 0 ]; List.iter (u32 b) [ 0; 0; 0; 0 ];
      u32 b (g32 outputs 88); u32 b thickness; u64 b 0);
  let granted = wait 32 in
  if Bytes.get_uint16_le granted 64 <> 1 then
    failwith (Printf.sprintf "allocation not granted: status %d reason %d"
                (Bytes.get_uint16_le granted 64) (Bytes.get_uint16_le granted 66));
  let allocation = g64 granted 88 and allocation_generation = g64 granted 96 in
  say "AllocationResult granted %dx%d pixels" (g32 granted 152) (g32 granted 156);

  (* 7. Slot 0: an even generation at 0, premultiplied BGRA from 4096, then Offer. *)
  let slot = Bytes.make 8 '\000' in
  Bytes.set_int64_le slot 0 2L;
  write_all memory slot 0 8;
  ignore (Unix.lseek memory 4096 Unix.SEEK_SET);
  (* The conformance host compares these exact bytes: opaque red, half green.
     A real bar would fill the allocation's pixel_width by pixel_height. *)
  let width = 2 and height = 1 and pixels = Bytes.of_string "\x00\x00\xff\xff\x00\x80\x00\x80" in
  write_all memory pixels 0 (Bytes.length pixels);
  let resource = 1L and resource_generation = 1L in
  write_record fd "offer" ring
    (ring_words 0x31433444 2
       [ 1L; 1L; 1L; 0L; 2L; resource; resource_generation; allocation; allocation_generation;
         output; output_generation; topology; Int64.of_int width; Int64.of_int height ]);
  let mine r = g64 r 56 = resource in
  let rec settle () =
    match Bytes.get_uint16_le (wait 33 ~fits:mine) 72 with
    | 1 -> settle ()
    | 2 -> ()
    | s -> failwith (Printf.sprintf "resource status %d" s)
  in
  settle ();
  let released = wait 0x10004 in
  say "ResourceStatus 1 then 2, SlotReleased reason=%Lu" (g64 released 104);

  (* 8. Frame demand, for a permit. *)
  submit 263 (fun b ->
      u64 b !transaction; id b epoch; id b grant; id b output; id b output_generation;
      u64 b 0; u64 b 0 (* output-wide: the host refuses a named allocation *); u64 b 1; u16 b 1);
  let permit = wait 36 in
  if Bytes.get_uint16_le permit 88 <> 1 then failwith "no frame permit";
  say "FramePermit ttl_ms=%d" (g32 permit 92);

  (* 9. One candidate: the panel surface, the image placed at its origin and,
     because the host requires exactly one, a target over the image. *)
  submit 262 (fun b ->
      u64 b !transaction; id b epoch; id b grant; u64 b 1; id b output; id b output_generation;
      id b facts; id b (g64 permit 80); u64 b 1; u16 b 1; u16 b 1; u16 b 1; u16 b 0;
      id b allocation; id b allocation_generation; id b (g64 granted 120); u16 b 1; u16 b 1;
      Buffer.add_subbytes b granted 172 8 (* the granted margins *);
      u32 b 0; u16 b 65535; u16 b 0; List.iter (u32 b) [ 0; 0; 0; 0; 0 ];
      id b resource; id b resource_generation; u16 b 0; u16 b 0; List.iter (u32 b) [ 0; 0; 0 ];
      u16 b 0; u16 b 1; List.iter (u64 b) [ 1; 1; 1 ]; List.iter (u32 b) [ 0; 0; width; height; 0 ]);
  let rec outcome () =
    let r = wait 35 in
    let kind = Bytes.get_uint16_le r 80 in
    say "CandidateOutcome kind=%d reason=%d" kind (Bytes.get_uint16_le r 82);
    if kind = 1 then outcome ()
  in
  outcome ();

  (* 11. Retire the image; its release comes once, when the last consumer lets go. *)
  submit 261 (fun b -> u64 b !transaction; id b epoch; id b grant; id b resource; id b resource_generation);
  say "ResourceReleased reason=%d" (Bytes.get_uint16_le (wait 34 ~fits:mine) 72)

let failing run =
  try run () with
  | Refused (what, errno) ->
      Printf.eprintf "%s refused: errno %d\n" what errno;
      exit 1
  | Failure why | Unix.Unix_error (_, why, _) ->
      prerr_endline why;
      exit 1

let () =
  match List.tl (Array.to_list Sys.argv) with
  | [ "content-proof"; "--socket"; path ] -> failing (fun () -> content_proof path)
  | [] ->
      prerr_endline "usage: sophia_client FILE... | sophia_client content-proof --socket PATH";
      exit 2
  | names -> (
      match Sys.getenv_opt "SOPHIA_WM_INSPECT_SOCKET" with
      | None ->
          prerr_endline "SOPHIA_WM_INSPECT_SOCKET is not set: run this inside a session with inspection";
          exit 2
      | Some path ->
          failing (fun () ->
              let fd = dial path in
              attach fd nofid "" "";
              List.iter (fun name -> Printf.printf "== %s\n%s\n" name (read_file fd name)) names))
