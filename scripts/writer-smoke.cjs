"use strict";

// Exercise the CLI, writer and review modules at the supplied paths. In a
// release build all three come from the freshly extracted archive.
const assert = require("node:assert/strict");
const {createHash} = require("node:crypto");
const fs = require("node:fs");
const path = require("node:path");
const withCheckout = require("../examples/review/disposable.cjs");
const [, , cli, editor, modules] = process.argv;
assert(cli && editor && modules, "Usage: node scripts/writer-smoke.cjs SASH_EXE WRITER_EXE REVIEW_DIR");
const nativeEditor = fs.realpathSync.native(editor);
const start = require(path.join(fs.realpathSync.native(modules),"session.cjs"));

function sample(guide, prefix) {
  const commands = guide.split("`").filter(s => s.startsWith(prefix+" "));
  assert.equal(commands.length,1);
  // No shell, substitutions or argument parsing beyond these fixed examples.
  return commands[0].split(" ").slice(1);
}

function writerExceptions({cwd,run,sash},lang) {
  const guide = run(sash,["guide","--agent","writer","--lang",lang]);
  assert.ok(guide.includes("--encoding-path config=utf-8"));
  const find = sample(guide,"sash.exe find");
  const encoding = find.indexOf("--encoding-path");
  assert.ok(encoding > 0);
  assert.equal(find[encoding+1],"config/legacy=gbk");
  find[encoding+1] = "config=utf-8";

  const a = "config/a.cfg", b = "config/legacy/b.cfg";
  const file = name => path.join(cwd,name);
  fs.mkdirSync(file("config/legacy"),{recursive:true});
  fs.writeFileSync(file(a),"staged");
  run("git",["-c","core.autocrlf=false","add","--",a]);
  const index = fs.readFileSync(file(".git/index"));
  const original = "OLD OLD\r\n# OLD\n";
  fs.writeFileSync(file(a),original);
  // Even a file with no OLD hits must meet the explicit UTF-8 requirement.
  fs.writeFileSync(file(b),Buffer.from("\ufeffother","utf16le"));
  const refused = JSON.parse(run(sash,find,2));
  assert.equal(refused.complete,false);
  assert.equal(refused.verdict,"unknown");
  assert.equal(refused.baseline.exact_ready,false);
  assert.equal(refused.issues[0].path,b);
  assert.equal(refused.issues[0].reason,"encoding conflicts with BOM");
  assert.ok(!("text_check" in refused));
  assert.equal(fs.readFileSync(file(a),"utf8"),original);
  assert.deepEqual(fs.readFileSync(file(".git/index")),index);

  const keep = "# OLD\r\n";
  fs.writeFileSync(file(b),keep);
  const extra = "config/idle.cfg";
  fs.writeFileSync(file(extra),"idle\0");
  const binary = JSON.parse(run(sash,find,2));
  assert.equal(binary.reason,"review_incomplete_search");
  assert.equal(binary.issues[0].path,extra);
  assert.equal(binary.issues[0].code,"decoded_nul");
  assert.ok(!("text_check" in binary));
  fs.writeFileSync(file(extra),"空闲\r\n");
  const review = JSON.parse(run(sash,find));
  assert.equal(review.kind,"brief_review");
  assert.equal(review.files_read,3);
  assert.deepEqual(review.text_check,{strictly_decoded:{"utf-8":3},nul_free:true,without_old:1});
  assert.equal(review.boundary,"git_root");
  assert.ok(review.complete && review.baseline.exact_ready && review.baseline.index_ready && review.baseline.keep_on_verify);
  assert.deepEqual(review.issues,[]);
  assert.deepEqual(review.query.encoding_paths,["config=utf-8"]);
  assert.deepEqual(review.counts,[4,0]);
  assert.deepEqual(review.review.files.map(f => [f.path,f.rows]),[
    [a,[[1,[1,5],"OLD OLD"],[2,[3],"# OLD"]]],[b,[[1,[3],"# OLD"]]],
  ]);
  // Two occurrences on one edited line. The second file is kept in full.
  const args = [review.id,"--replace","OLD","NEW","working","2",
    "--keep-line",a+":2","--keep-line",b+":1","--write",a];
  const receipt = JSON.parse(run(nativeEditor,args));
  assert.equal(receipt.baseline_id,review.id);
  assert.equal(receipt.verdict,"passed");
  assert.equal(receipt.index_entries,"passed");
  assert.equal(receipt.checked_files,3);
  assert.equal(receipt.edits,2);
  assert.deepEqual(receipt.changed,[a]);
  assert.deepEqual(receipt.remaining,[{path:a,positions:[[2,3]]},{path:b,positions:[[1,3]]}]);
  assert.equal(fs.readFileSync(file(a),"utf8"),"NEW NEW\r\n# OLD\n");
  assert.equal(fs.readFileSync(file(b),"utf8"),keep);
  assert.equal(fs.readFileSync(file(extra),"utf8"),"空闲\r\n");
  assert.deepEqual(fs.readFileSync(file(".git/index")),index);
}

function renameGuide({cwd,run,sash},lang) {
  const a = "src/a.ini", b = "src/b.ini";
  const guide = run(sash,["guide","--agent","rename","--lang",lang]);
  const find = ["find","OLD","--also","NEW","--scope","working","--suffix",".ini",
    "--review","--brief","--preview-keep-prefix","# keep ","--ascii-json"];
  const write = ["--replace","OLD","NEW","working","2","--keep-line",a+":2",
    "--keep-line",b+":1","--write",a];
  // Check the guide as text. Only execute fixed argv, including the trailing space.
  const examples = guide.split("`").filter(s => s.startsWith("sash.exe find ") || s.startsWith("sash-edit.exe ID "));
  assert.deepEqual(examples,[
    "sash.exe "+find.map(s => s==="# keep " ? "'# keep '" : s).join(" "),
    "sash-edit.exe ID "+write.join(" "),
  ]);
  const {notes,blocks} = releaseExamples("0.30.0");
  const bin = "C:\\Tools\\Sash\\";
  const expected = ["sash.exe guide --agent rename --lang "+lang,...examples].map(s => bin+s+"\n");
  const sections = notes.split("\n## 中文\n");
  assert.equal(sections.length,2);
  assert.equal(blocks.length,6);
  const index = lang==="en" ? 0 : 1;
  assert.deepEqual(blocks.slice(index*3,index*3+3),expected);
  for (const line of expected) assert.ok(sections[index].includes(line));

  const file = name => path.join(cwd,name);
  const snapshot = () => [a,b,"skip.ini","other.txt",".gitignore",".git/index"].map(p => fs.readFileSync(file(p)));
  const wide = word => Buffer.from("\ufeff# keep"+word+"="+word+"\r\n# keep OLD OLD\n","utf16le");
  fs.mkdirSync(file("src"));
  fs.writeFileSync(file(b),"staged");
  fs.writeFileSync(file(".gitignore"),"skip.ini\n");
  run("git",["-c","core.autocrlf=false","add","--",b,".gitignore"]);
  fs.writeFileSync(file(a),wide("OLD"));
  fs.writeFileSync(file(b),"# keep OLD");
  fs.writeFileSync(file("skip.ini"),"OLD");
  fs.writeFileSync(file("other.txt"),"OLD");
  const before = snapshot();
  const missing = JSON.parse(run(sash,find.map(s => s==="# keep " ? "# absent " : s),2));
  assert.equal(missing.preview.unavailable,"prefix_not_found");

  const review = () => {
    const p = JSON.parse(run(sash,find));
    assert.match(p.id,/^R[A-Za-z0-9]{24}$/);
    assert.equal(p.kind,"brief_review");
    assert.ok(p.complete && p.baseline.exact_ready && p.baseline.index_ready && p.baseline.keep_on_verify);
    assert.equal(p.boundary,"git_root");
    assert.deepEqual(p.issues,[]);
    assert.deepEqual(p.query,{query:"OLD",also:["NEW"],scope:"working",globs:["*.ini"]});
    assert.deepEqual(p.counts,[5,0]);
    assert.deepEqual(p.review.files,[
      {path:a,encoding:"utf-16le",count:4,rows:[[1,[7,11],"# keepOLD=OLD"],[2,[8,12],"# keep OLD OLD"]]},
      {path:b,encoding:"utf-8",count:1,rows:[[1,[8],"# keep OLD"]]},
    ]);
    assert.deepEqual(p.preview,{rule:{keep_prefix:"# keep "},expect:2,write:[a],keep_lines:[a+":2",b+":1"]});
    assert.deepEqual(snapshot(),before);
    return p.id;
  };
  // Omitting the kept-only file's exception would add an unapproved target.
  const incomplete = write.slice();
  incomplete.splice(incomplete.lastIndexOf("--keep-line"),2);
  const refused = JSON.parse(run(nativeEditor,[review(),...incomplete],1));
  assert.deepEqual([refused.verdict,refused.reason,refused.written],["stopped","targets_mismatch",[]]);
  assert.deepEqual(snapshot(),before);

  const id = review();
  const receipt = JSON.parse(run(nativeEditor,[id,...write]));
  assert.match(receipt.id,/^R[A-Za-z0-9]{24}$/);
  assert.notEqual(receipt.id,id);
  assert.deepEqual(receipt,{
    schema_version:1,kind:"edit_receipt",verdict:"passed",baseline_id:id,id:receipt.id,
    scope:"working",checked_files:2,edits:2,counts:[3,2],index_entries:"passed",changed:[a],
    remaining:[{path:a,positions:[[2,8],[2,12]]},{path:b,positions:[[1,8]]}],
  });
  assert.deepEqual(snapshot(),[wide("NEW"),...before.slice(1)]);
}

function guidePages({cwd,run,sash},lang) {
  const guide = run(sash,["guide","--agent","writer","--lang",lang]);
  const file = "config/service.cfg";
  const name = path.join(cwd,file);
  const first = "OLD=1\r\n" + "\r\n".repeat(99);
  const last = "lock_edit=1\r\n";
  fs.mkdirSync(path.dirname(name));
  fs.writeFileSync(name,first+last);
  run("git",["-c","core.autocrlf=false","add","--",file]);
  const index = () => fs.readFileSync(path.join(cwd,".git/index"));
  const before = index();

  // The directory example still runs unmodified below. For a named file
  // request the text and Git inventory with the same literal review.
  const find = sample(guide,"sash.exe find");
  const start = find.indexOf("--path"), end = find.indexOf("--review");
  assert(start > 0 && end > start);
  find.splice(start,end-start,"--path",file,"--read-paths","--changes");
  const checks = JSON.parse(run(sash,find));
  assert.equal(checks.kind,"review_checks");
  assert.equal(checks.complete,true);
  const {proposal,read,changes} = checks;
  assert.equal(proposal.kind,"brief_review");
  assert.equal(read.baseline_id,proposal.id);
  assert.deepEqual(changes.changes.map(c => c.path),[file]);
  assert.equal(read.items.length,1);
  const item = read.items[0];
  assert.deepEqual([item.path,item.text,item.next_line,item.issue],[file,first,101,null]);

  const page = sample(guide,"sash.exe read");
  assert.deepEqual(page,["read","--if-unchanged","ID","--start","N","FILE","--ascii-json"]);
  const args = page.map(s => ({ID:proposal.id,N:String(item.next_line),FILE:item.path})[s] ?? s);
  const result = JSON.parse(run(sash,args));
  assert.equal(result.baseline_id,proposal.id);
  assert.equal(result.complete,true);
  assert.deepEqual(result.items.map(i => [i.path,i.text,i.next_line,i.issue]),[[file,last,null,null]]);
  assert.equal(fs.readFileSync(name,"utf8"),first+last);

  // Drift outside the requested lines must invalidate even an identical tail.
  fs.writeFileSync(name,first.replace("OLD=1","OLD=2")+last);
  const stale = JSON.parse(run(sash,args,2));
  assert.equal(stale.complete,false);
  assert.equal(stale.items[0].issue,"changed_since_search");
  assert(!JSON.stringify(stale).includes("lock_edit"));
  assert.deepEqual(index(),before);
}

async function largeBatch({cwd,env,run,sash}) {
  const dir = "x".repeat(154);
  const names = Array.from({length:64},(_,i) => dir+"/"+String(i).padStart(2,"0")+".ini");
  const file = name => path.toNamespacedPath(path.join(cwd,name));
  const contents = word => Buffer.from("# OLD\r\nkey="+word+"\r\n# OLD\r\n");
  fs.mkdirSync(file(dir));
  for (const name of names) fs.writeFileSync(file(name),contents("OLD"));
  run("git",["-c","core.longpaths=true","-c","core.autocrlf=false","add","--",dir]);
  const index = fs.readFileSync(file(".git/index"));
  function checkFiles(word) {
    for (const name of names) assert.deepEqual(fs.readFileSync(file(name)),contents(word));
    assert.deepEqual(fs.readFileSync(file(".git/index")),index);
  }

  // Even without the program and literal arguments, the approved path list
  // alone exceeds CreateProcessW's limit. Neither host should ask to run it.
  const exceptions = keys => keys.flatMap(k => [k+":1",k+":3"]);
  const expanded = [...exceptions(names).flatMap(k => ["--keep-line",k]),"--write",...names];
  assert.ok(expanded.join(" ").length > 32767);
  const form = {old:"OLD",new:"NEXT",scope:"tracked",paths:[dir]};
  const host = {cwd,env,sash,nativeEditor};
  const write = names.map((_,i) => i+1);
  const keep = write.flatMap(k => [[k,1],[k,3]]);
  const tooLong = {code:"SASH_WINDOWS_COMMAND_TOO_LONG"};
  let requests = 0;
  const refuse = () => { requests++; return false; };
  const session = await start({...host,approve:refuse},form);
  const original = JSON.parse(session.text);
  await assert.rejects(session.request({id:original.id,expect:64,write,keep}),tooLong);
  assert.equal(requests,0);
  checkFiles("OLD");
  await assert.rejects(start.propose({...host,chooseAndApprove:refuse},form,{keepPrefix:"# "}),tooLong);
  assert.equal(requests,0);
  checkFiles("OLD");

  // A separate approval for this fixture only, based on a fresh review.
  // Check every number, original row and exception against the fixture.
  const review = JSON.parse(run(sash,["find","OLD","--also","NEXT","--scope","tracked",
    "--path",dir,"--review","--numbered","--ascii-json"]));
  assert.equal(review.kind,"numbered_review");
  assert.equal(review.cli_exit,0);
  assert.equal(review.verdict,"observed");
  assert.equal(review.complete,true);
  assert.equal(review.boundary,"git_root");
  assert.deepEqual(review.issues,[]);
  assert.deepEqual(review.query,{query:"OLD",also:["NEXT"],scope:"tracked",paths:[dir]});
  assert.equal(review.files_read,64);
  assert.deepEqual(review.counts,[192,0]);
  assert.ok(review.baseline.exact_ready && review.baseline.index_ready && review.baseline.keep_on_verify);
  assert.match(review.id,/^R[A-Za-z0-9]{24}$/);
  assert.notEqual(review.id,original.id);
  assert.deepEqual(review.review.files,names.map((name,i) => ({
    file:i+1,path:name,encoding:"utf-8",count:3,rows:[[1,[3],"# OLD"],[2,[5],"key=OLD"],[3,[3],"# OLD"]],
  })));
  checkFiles("OLD");
  const approved = [review.id,"--replace","OLD","NEXT","tracked","64",
    ...exceptions(write).flatMap(k => ["--keep-row",k]),"--write-files",...write.map(String)];
  const receipt = JSON.parse(run(nativeEditor,approved));
  assert.match(receipt.id,/^R[A-Za-z0-9]{24}$/);
  assert.notEqual(receipt.id,review.id);
  assert.deepEqual(receipt,{
    schema_version:1,kind:"edit_receipt",verdict:"passed",baseline_id:review.id,id:receipt.id,
    scope:"tracked",checked_files:64,edits:64,counts:[128,64],index_entries:"passed",changed:names,
    remaining:names.map(name => ({path:name,positions:[[1,3],[3,3]]})),
  });
  checkFiles("NEXT");

  // Both rules change every file. The same 128 protected rows still
  // exceed the Windows limit if the host substitutes their full paths.
  for (const name of names) fs.writeFileSync(file(name),contents("OLD NEXT"));
  const rules = ["--pair","OLD","NEXT","--pair","NEXT","AFTER","--scope","tracked"];
  const numbered = JSON.parse(run(sash,["find",...rules,"--path",dir,
    "--review","--numbered","--limit","1","--ascii-json"]));
  assert.equal(numbered.kind,"numbered_pair_review");
  assert.equal(numbered.verdict,"observed");
  assert.equal(numbered.complete,true);
  assert.deepEqual(numbered.counts,[192,64,64,0]);
  assert.ok(numbered.baseline.exact_ready && numbered.baseline.index_ready && numbered.baseline.keep_on_verify);
  assert.deepEqual(numbered.review.files,names.map((name,i) => ({
    file:i+1,path:name,encoding:"utf-8",count:4,rows:[
      [1,[[0,3]],"# OLD"],[2,[[0,5],[2,9]],"key=OLD NEXT"],[3,[[0,3]],"# OLD"],
    ],
  })));
  const batch = [numbered.id,...rules,"--expect","128","--receipt",
    ...exceptions(write).flatMap(k => ["--keep-row",k]),"--write-files",...write.map(String)];
  assert.ok(batch.join(" ").length < 3000);
  checkFiles("OLD NEXT");
  const result = JSON.parse(run(nativeEditor,batch));
  assert.equal(result.verdict,"passed");
  assert.equal(result.verification.baseline_id,numbered.id);
  assert.equal(result.verification.index_entries.verdict,"passed");
  assert.equal(result.verification.replacement.verified_replacements,128);
  assert.deepEqual(result.verification.receipt,{changed:names,remaining:names.flatMap(name => [
    {path:name,pattern:0,positions:[[1,3],[3,3]]},
    {path:name,pattern:2,positions:[[2,5]]},
  ])});
  checkFiles("NEXT AFTER");

  // Start a fresh review of the same fixture. All 192 remaining positions
  // must round-trip through the original numbers, without repeating paths.
  for (const name of names) fs.writeFileSync(file(name),contents("OLD NEXT"));
  const table = run(sash,["find",...rules,"--path",dir,"--review","--numbered","--file-table","--ascii-json"]);
  const again = JSON.parse(table);
  assert.equal(again.kind,"numbered_pair_table");
  assert.ok(again.complete && again.baseline.exact_ready && again.baseline.index_ready && again.baseline.keep_on_verify);
  assert.deepEqual(again.issues,[]);
  assert.deepEqual(again.query,numbered.query);
  assert.deepEqual(again.counts,numbered.counts);
  assert.deepEqual(again.review.columns,["file","suffix","encoding","count","rows"]);
  assert.equal(again.review.path_prefix,dir+"/");
  const tableFiles = again.review.files.map(([file,suffix,encoding,count,rows]) =>
    ({file,path:again.review.path_prefix+suffix,encoding,count,rows}));
  assert.deepEqual(tableFiles,numbered.review.files);
  assert.ok(Buffer.byteLength(table) < Buffer.byteLength(JSON.stringify(numbered))/2);
  assert.notEqual(again.id,numbered.id);
  console.log("PASS file table restores all 64 paths and 256 original positions");
  const short = run(nativeEditor,[again.id,"--numbered",...batch.slice(1)]);
  const compact = JSON.parse(short);
  assert.equal(compact.kind,"numbered_pair_receipt");
  assert.equal(compact.baseline_id,again.id);
  assert.equal(compact.edits,128);
  assert.equal(compact.index_entries,"passed");
  assert.equal(compact.verdict,"passed");
  assert.ok(Buffer.byteLength(short) < 3000 && !short.includes(dir));
  const fromReview = n => tableFiles[n-1].path;
  assert.deepEqual({
    changed:compact.changed.map(fromReview),
    remaining:compact.remaining.map(([n,pattern,positions]) => ({path:fromReview(n),pattern,positions})),
  },result.verification.receipt);
  checkFiles("NEXT AFTER");
  console.log("PASS numbered receipt restores all 64 paths and 192 positions");

  // Exercise the actual modules from the archive. The decision here is
  // specific to the known fixture and independent of any program output.
  for (const name of names) fs.writeFileSync(file(name),contents("OLD NEXT"));
  const search = {pairs:[["OLD","NEXT"],["NEXT","AFTER"]],scope:"tracked",paths:[dir]};
  const expectedRemaining = names.flatMap(path => [
    {path,pattern:0,line:1,column:3}, {path,pattern:2,line:2,column:5}, {path,pattern:0,line:3,column:3},
  ]);
  let decisions = 0;
  const checked = await start.proposePairs({...host,chooseAndApprove(text) {
    decisions++;
    const {review,rule,invocation} = JSON.parse(text);
    assert.deepEqual(rule,{keepPrefix:"# "});
    assert.deepEqual(review.files,numbered.review.files);
    assert.deepEqual(invocation.search,search);
    assert.deepEqual(invocation.argv,[review.id,...batch.slice(1)]);
    assert.equal(invocation.program,nativeEditor);
    assert.equal(invocation.matchPolicy,"simultaneous");
    assert.deepEqual(invocation.expectedRemaining,expectedRemaining);
    checkFiles("OLD NEXT");
    return {id:review.id,expect:128,write,keep};
  }},search,{keepPrefix:"# "});
  assert.equal(decisions,1);
  assert.deepEqual(checked.changed,names);
  assert.deepEqual(checked.remaining,expectedRemaining);
  assert.equal(checked.edits,128);
  assert.equal(checked.indexSame,true);
  checkFiles("NEXT AFTER");
  console.log("PASS native paired proposal handles 64 files and all 192 remaining positions");
}

function pairedReview({cwd,run,sash}) {
  // B is both a source and a destination. A single-pair writer must
  // decline this ID even if the requested first pair and count match.
  const name = "设置 [user].ini";
  const file = path.join(cwd,name);
  const index = path.join(cwd,".git/index");
  const bytes = line => Buffer.from("\ufeff"+line+"\r\n# A B\r\n","utf16le");
  fs.writeFileSync(file,bytes("local staged content"));
  run("git",["-c","core.autocrlf=false","add","--",name]);
  const staged = fs.readFileSync(index);
  fs.writeFileSync(file,bytes("A B"));
  const query = JSON.parse(run(sash,["find","--pair","A","B","--pair","B","C",
    "--scope","tracked","--keep-line",name+":2","--review","--brief","--ascii-json"]));
  assert.equal(query.kind,"brief_pair_review");
  assert.equal(query.baseline.planned_replacements,2);
  assert.equal(query.baseline.exact_ready,true);
  assert.equal(query.baseline.index_ready,true);
  assert.deepEqual(query.review.files[0].rows,[
    [1,[[0,1],[2,3]],"A B"],[2,[[0,3],[2,5]],"# A B"],
  ]);
  const stopped = JSON.parse(run(nativeEditor,[query.id,"--replace","A","B","tracked","1",
    "--keep-line",name+":2","--write",name],1));
  assert.equal(stopped.phase,"plan");
  assert.deepEqual(stopped.written,[]);
  assert.deepEqual(fs.readFileSync(file),bytes("A B"));
  assert.deepEqual(fs.readFileSync(index),staged);

  const verify = ["verify",query.id,"--receipt","--ascii-json"];
  fs.writeFileSync(file,bytes("C C"));
  assert.equal(JSON.parse(run(sash,verify,1)).replacement.verdict,"failed");
  fs.writeFileSync(file,bytes("B C"));
  const checked = JSON.parse(run(sash,verify));
  assert.equal(checked.verdict,"passed");
  assert.equal(checked.index_entries.verdict,"passed");
  assert.deepEqual(checked.receipt.remaining,[
    {path:name,pattern:0,positions:[[2,3]]},
    {path:name,pattern:2,positions:[[1,1],[2,5]]},
  ]);
  assert.deepEqual(fs.readFileSync(index),staged);
}

function pairedWriter({cwd,run,sash}) {
  const a = "a 费用.ini", b = "b.ini", c = "c.ini", d = "d.ini";
  const put = (name,data) => fs.writeFileSync(path.join(cwd,name),data);
  const snapshot = () => [a,b,c,d,".git/index"].map(name => fs.readFileSync(path.join(cwd,name)));
  const stage = (...names) => run("git",["-c","core.autocrlf=false","add","--",...names]);
  const wide = line => Buffer.from("\ufeff"+line+"\r\n# A LONG","utf16le");
  const gbk = word => Buffer.concat([Buffer.from([0xc2,0xa9]),Buffer.from("="+word+"\r\n")]);
  put(a,"already staged");
  put(c,"# A");
  put(d,"10");
  stage(a,c,d);
  put(a,wide("🙂 A LONG"));
  put(b,gbk("LONG"));
  const pairs = ["--pair","A","LONG","--pair","LONG","A"];
  const find = ["find",...pairs,"--scope","working","--encoding-path",b+"=gbk","--ascii-json"];
  const review = (status=0) => JSON.parse(run(sash,[...find,"--review","--brief"],status));
  const keep = ["--keep-line",a+":2","--keep-line",c+":1"];
  function approve(id,{rules=pairs,scope="working",count="3",files=[a,b]}={}) {
    return [id,...rules,"--scope",scope,"--expect",count,"--receipt",...keep,"--write",...files];
  }
  function refuse(id,options) {
    const before = snapshot();
    const report = JSON.parse(run(nativeEditor,approve(id,options),1));
    assert.deepEqual(snapshot(),before);
    assert.equal(report.verdict,"stopped");
    assert.equal(report.partial_path,null);
    assert.deepEqual(report.written,[]);
  }

  // Identical reviewed bytes and counts cannot authorize a different mapping.
  const original = review();
  refuse(original.id,{rules:["--pair","A","LONG","--pair","LONG","B"]});
  refuse(original.id,{rules:["--pair","LONG","A","--pair","A","LONG"]});
  refuse(original.id,{scope:"tracked"});
  refuse(original.id,{count:"4"});
  refuse(original.id,{files:[a,c]});
  refuse(JSON.parse(run(sash,find)).id);
  refuse(JSON.parse(run(sash,["verify",original.id,...keep,"--receipt","--ascii-json"],1)).id);
  put(a,wide("x".repeat(1100)+" A LONG"));
  const clipped = review(2);
  assert.equal(clipped.reason,"review_clipped_line");
  refuse(clipped.id);
  put(a,wide("🙂 A LONG"));
  put(d,"11");
  refuse(original.id);
  stage(d);
  put(d,"10");
  refuse(original.id); // Only the index has changed.

  const fresh = review();
  assert.equal(fresh.kind,"brief_pair_review");
  assert.equal(fresh.baseline.keep_on_verify,true);
  assert.deepEqual(fresh.review.files,[
    {path:a,encoding:"utf-16le",count:4,rows:[[1,[[0,3],[2,5]],"🙂 A LONG"],[2,[[0,3],[2,5]],"# A LONG"]]},
    {path:b,encoding:"gbk",count:1,rows:[[1,[[2,3]],"漏=LONG"]]},
    {path:c,encoding:"utf-8",count:1,rows:[[1,[[0,3]],"# A"]]},
  ]);
  const before = snapshot();
  const wire = run(nativeEditor,approve(fresh.id));
  assert.doesNotMatch(wire,/[^\x00-\x7f]/);
  const report = JSON.parse(wire);
  assert.equal(report.verdict,"passed");
  assert.deepEqual(report.written,[a,b]);
  assert.deepEqual(snapshot(),[wide("🙂 LONG A"),gbk("A"),...before.slice(2)]);
  const v = report.verification;
  assert.equal(v.baseline_id,fresh.id);
  assert.match(v.id,/^R[A-Za-z0-9]{24}$/);
  assert.notEqual(v.id,fresh.id);
  assert.equal(v.index_entries.verdict,"passed");
  assert.equal(v.replacement.verified_replacements,3);
  assert.deepEqual(v.receipt,{changed:[a,b],remaining:[
    {path:a,pattern:0,positions:[[1,8],[2,3]]},
    {path:a,pattern:2,positions:[[1,3],[2,5]]},
    {path:b,pattern:0,positions:[[1,3]]},
    {path:c,pattern:0,positions:[[1,3]]},
  ]});
}

// Check fixed argument lists before any invocation. Never pass notes to a shell.
function releaseExamples(version) {
  const notes = fs.readFileSync(path.join(__dirname,"../docs/releases/v"+version+".md"),"utf8")
    .replace(/\r\n/g,"\n");
  const blocks = [...notes.matchAll(/^```powershell\n([\s\S]*?)^```$/gm)].map(m => m[1]);
  return {notes,blocks};
}

function selectiveReceipt({cwd,run,sash},stageElsewhere) {
  const a = "config/active.ini", b = "config/legacy.ini", quiet = "config/quiet.ini";
  const file = name => path.join(cwd,name);
  const write = (name,body) => fs.writeFileSync(file(name),body);
  const read = name => fs.readFileSync(file(name));
  const stage = (...names) => run("git",["-c","core.autocrlf=false","add","--",...names]);
  const find = ["find","topic","--also","topic.v2","--scope","tracked","--path","config",
    "--encoding-path","config=utf-8","--review","--brief","--ascii-json"];
  const edit = ["--replace","topic","topic.v2","tracked","1",
    "--keep-hit",a+":1:12","--keep-file",b,"--write",a];
  const commands = ["sash.exe "+find.join(" ")+"\n","sash-edit.exe ID "+edit.join(" ")+"\n"];
  assert.deepEqual(releaseExamples("0.34.0").blocks,[...commands,...commands]);

  fs.mkdirSync(file("config"));
  write(a,"staged before review\n");
  write(b,"replay=topic\n");
  write(quiet,"mode=local\n");
  write("notes.txt","initial\n");
  stage(a,b,quiet,"notes.txt");
  const before = "live=topic topic.v2\r\n";
  write(a,before);
  write("notes.txt","unrelated\n");
  const review = JSON.parse(run(sash,find));
  assert.equal(review.kind,"brief_review");
  assert.ok(review.complete && review.boundary==="git_root" && review.baseline.exact_ready &&
    review.baseline.index_ready && review.baseline.keep_on_verify && review.baseline.keep_hit_on_verify);
  assert.deepEqual(review.issues,[]);
  assert.equal(review.files_read,3);
  assert.deepEqual(review.counts,[3,1]);
  assert.deepEqual(review.review.files.map(f => [f.path,f.rows]),[
    [a,[[1,[6,12],"live=topic topic.v2"]]],[b,[[1,[8],"replay=topic"]]],
  ]);

  // Both cases have identical worktree contents. Only an out-of-scope stage differs.
  if (stageElsewhere) stage("notes.txt");
  const index = read(".git/index");
  const reply = JSON.parse(run(nativeEditor,[review.id,...edit],stageElsewhere ? 1 : 0));
  assert.equal(reply.baseline_id,review.id);
  if (stageElsewhere) {
    assert.equal(reply.verdict,"stopped");
    assert.equal(reply.phase,"plan");
    assert.equal(reply.sash.reason,"staged_entries_changed");
    assert.deepEqual(reply.written,[]);
  } else {
    // The report is complete without a third command. OLD also occurs inside NEW.
    assert.match(reply.id,/^R[A-Za-z0-9]{24}$/);
    assert.notEqual(reply.id,review.id);
    assert.deepEqual(reply,{
      schema_version:1,kind:"edit_receipt",baseline_id:review.id,id:reply.id,
      verdict:"passed",index_entries:"passed",scope:"tracked",checked_files:3,
      edits:1,counts:[3,2],changed:[a],
      remaining:[{path:a,positions:[[1,6],[1,15]]},{path:b,positions:[[1,8]]}],
    });
  }
  assert.equal(read(a).toString(),stageElsewhere ? before : "live=topic.v2 topic.v2\r\n");
  assert.equal(read(b).toString(),"replay=topic\n");
  assert.equal(read(quiet).toString(),"mode=local\n");
  assert.equal(read("notes.txt").toString(),"unrelated\n");
  assert.deepEqual(read(".git/index"),index);
}

function releaseMatchHeaders({cwd,run,sash}) {
  const {notes,blocks} = releaseExamples("0.29.0");
  const bin = "C:\\Tools\\Sash\\";
  const commands = [
    bin+"sash.exe find OLD --also NEW --suffix .ini --scope working --review --brief --read-matches --lines 1 --ascii-json\n",
    bin+"sash-edit.exe ID --replace OLD NEW working 2 --keep-line north.ini:2 --write south.ini\n",
  ];
  // Pin the two commands in each language before taking their literal argv.
  assert.deepEqual(blocks,[...commands,...commands]);
  const languages = notes.split("\n## 中文\n");
  assert.equal(languages.length,2);
  for (const section of languages) {
    for (const command of commands) assert.ok(section.includes(command));
  }
  const [find,write] = blocks.slice(0,2).map(line => line.trimEnd().split(" ").slice(1));
  const a = "north.ini", b = "south.ini", c = "west.ini";
  const file = name => path.join(cwd,name);
  const wide = word => Buffer.from("\ufeffedit=yes\r\nname="+word+","+word+"\r\n","utf16le");
  fs.writeFileSync(file(a),"edit=no\nname=OLD,OLD\n");
  fs.writeFileSync(file(c),"note=NEW\n");
  run("git",["-c","core.autocrlf=false","add","--",a,c]);
  fs.writeFileSync(file(b),wide("OLD"));
  const snapshot = () => [a,b,c,".git/index"].map(name => fs.readFileSync(file(name)));
  const before = snapshot();

  const checks = JSON.parse(run(sash,find));
  const {proposal:p,read} = checks;
  assert.equal(checks.kind,"review_checks");
  assert.equal(p.kind,"brief_review");
  for (const part of [checks,p,read]) {
    assert.equal(part.cli_exit,0);
    assert.equal(part.complete,true);
  }
  assert.equal(p.boundary,"git_root");
  assert.equal(p.files_read,3);
  assert.deepEqual(p.issues,[]);
  assert.deepEqual(p.query,{query:"OLD",also:["NEW"],globs:["*.ini"],scope:"working"});
  assert.deepEqual(p.counts,[4,1]);
  assert.ok(p.baseline.exact_ready && p.baseline.index_ready && p.baseline.keep_on_verify);
  const rows = [[2,[6,10],"name=OLD,OLD"]];
  assert.deepEqual(p.review.files,[
    {path:a,encoding:"utf-8",count:2,rows},{path:b,encoding:"utf-16le",count:2,rows},
  ]);
  assert.match(p.id,/^R[A-Za-z0-9]{24}$/);
  assert.equal(read.baseline_id,p.id);
  const sha = bytes => createHash("sha256").update(bytes).digest("hex");
  assert.deepEqual(read.items,[
    {path:a,encoding:"utf-8",sha256:sha(before[0]),start:1,end:1,text:"edit=no\n",next_line:2,issue:null},
    {path:b,encoding:"utf-16le",sha256:sha(before[1]),start:1,end:1,text:"edit=yes\r\n",next_line:2,issue:null},
  ]);
  assert.deepEqual(snapshot(),before);

  // Only the fixed fixture above is approved. The matching rows are identical.
  const receipt = JSON.parse(run(nativeEditor,[p.id,...write.slice(1)]));
  assert.match(receipt.id,/^R[A-Za-z0-9]{24}$/);
  assert.notEqual(receipt.id,p.id);
  assert.deepEqual(receipt,{
    schema_version:1,kind:"edit_receipt",verdict:"passed",baseline_id:p.id,id:receipt.id,
    scope:"working",checked_files:3,edits:2,counts:[2,3],index_entries:"passed",changed:[b],
    remaining:[{path:a,positions:[[2,6],[2,10]]}],
  });
  assert.deepEqual(snapshot(),[before[0],wide("NEW"),before[2],before[3]]);
}

function checkThemeReview(result,file,lastLine) {
  const {proposal:p} = result;
  assert.equal(result.kind,"review_checks");
  assert.equal(result.complete,true);
  assert.equal(p.kind,"brief_review");
  assert.equal(p.complete,true);
  assert.equal(p.boundary,"git_root");
  assert.equal(p.files_read,1);
  assert.match(p.id,/^R[A-Za-z0-9]{24}$/);
  assert.deepEqual(p.issues,[]);
  assert.deepEqual(p.query,{query:"OLD",also:["NEW"],paths:[file],scope:"tracked"});
  assert.deepEqual(p.counts,[2,0]);
  assert.ok(p.baseline.exact_ready && p.baseline.index_ready && p.baseline.keep_on_verify);
  assert.deepEqual(p.review.files,[{path:file,encoding:"utf-16le",count:2,
    rows:[[1,[3],"# OLD"],[lastLine,[1],"OLD=蓝"]]}]);
}

function releaseBytePages({cwd,run,sash}) {
  const file = "config/theme.ini";
  const name = path.join(cwd,file);
  const line = "# "+"蓝".repeat(18)+"\r\n";
  const first = "# OLD\r\n"+line.repeat(135);
  const last = line.repeat(63)+"OLD=蓝\n";
  const raw = head => Buffer.from("\ufeff"+head+last,"utf16le");
  const bytes = raw(first);
  fs.mkdirSync(path.dirname(name));
  fs.writeFileSync(name,bytes);
  run("git",["-c","core.autocrlf=false","add","--",file]);
  const index = () => fs.readFileSync(path.join(cwd,".git/index"));
  const before = index();

  const limit = 16384;
  const flags = ["--page-bytes",String(limit),"--ascii-json"];
  const find = ["find","OLD","--also","NEW","--path",file,"--review","--brief","--read-paths",...flags];
  const page = (start,id) => ["read",file,"--start",String(start),"--if-unchanged",id,...flags];
  const {blocks} = releaseExamples("0.28.0");
  assert.deepEqual(blocks.slice(0,2),[find,page(137,"ID")].map(args =>
    "C:\\Tools\\Sash\\sash.exe "+args.join(" ")+"\n"));

  function call(args,status=0) {
    const wire = run(sash,args,status);
    assert.doesNotMatch(wire,/[^\x00-\x7f]/);
    assert.equal(wire.at(-1),"\n");
    const size = Buffer.byteLength(wire)-1; // Only the final LF is outside the cap.
    assert.ok(size <= limit,`${args[0]} returned ${size} JSON bytes, limit ${limit}`);
    const result = JSON.parse(wire);
    assert.equal(result.cli_exit,status);
    assert.equal(result.complete,status===0);
    return result;
  }

  const checks = call(find);
  checkThemeReview(checks,file,200);
  const {id} = checks.proposal;
  const sha256 = createHash("sha256").update(bytes).digest("hex");
  function checkPage(read,start,end,text,next_line) {
    assert.equal(read.baseline_id,id);
    assert.equal(read.complete,true);
    assert.deepEqual(read.items,[{path:file,encoding:"utf-16le",sha256,start,end,text,next_line,issue:null}]);
  }
  checkPage(checks.read,1,136,first,137);
  const next = page(checks.read.items[0].next_line,id);
  checkPage(call(next),137,200,last,null);
  assert.deepEqual(fs.readFileSync(name),bytes);

  // Changing only the first page must invalidate the unchanged tail.
  fs.writeFileSync(name,raw(first.replace("OLD","NEW")));
  const stale = call(next,2);
  assert.equal(stale.baseline_id,id);
  assert.deepEqual(stale.items.map(i => [i.path,i.issue,i.text]),[[file,"changed_since_search",""]]);
  assert.deepEqual(index(),before);
}

function releaseReadback({cwd,run,sash}) {
  const file = "config/theme.ini";
  const name = path.join(cwd,file);
  const first = "# OLD\r\n"+"#\r\n".repeat(99);
  const text = key => first+key+"=蓝\n";
  const raw = key => Buffer.from("\ufeff"+text(key),"utf16le");
  fs.mkdirSync(path.dirname(name));
  fs.writeFileSync(name,raw("OLD"));
  run("git",["-c","core.autocrlf=false","add","--",file]);
  const index = () => fs.readFileSync(path.join(cwd,".git/index"));
  const before = index();
  const find = ["find","OLD","--also","NEW","--path",file,"--review","--brief","--read-paths"];
  const write = ["--replace","OLD","NEW","tracked","1","--keep-line",file+":1","--read-written","--write",file];
  const sized = ["--lines","101","--ascii-json"];
  const page = (id,flag) => ["read","--if-unchanged",id,flag,"101",file,"--ascii-json"];
  const {blocks} = releaseExamples("0.27.0");
  const bin = "C:\\Tools\\Sash\\";
  assert.deepEqual(blocks,[
    bin+"sash.exe "+[...find,...sized].join(" ")+"\n",
    bin+"sash-edit.exe ID "+write.join(" ")+"\n",
    bin+"sash.exe "+page("ID","--lines").join(" ")+"\n",
    bin+"sash.exe "+page("ID","--start").join(" ")+"\n",
  ]);
  const read = (...args) => JSON.parse(run(sash,args));
  function checkPage(result,id,expected,next) {
    assert.equal(result.complete,true);
    assert.equal(result.baseline_id,id);
    assert.deepEqual(result.items.map(i => [i.path,i.encoding,i.text,i.next_line,i.issue]),
      [[file,"utf-16le",expected,next,null]]);
  }
  const split = read(...find,"--ascii-json");
  assert.equal(split.complete,true);
  checkPage(split.read,split.proposal.id,first,101);
  checkPage(read(...page(split.proposal.id,"--start")),split.proposal.id,"OLD=蓝\n",null);
  const result = read(...find,...sized);
  const {proposal:p} = result;
  checkThemeReview(result,file,101);
  checkPage(result.read,p.id,text("OLD"),null);
  assert.deepEqual(index(),before);
  assert.deepEqual(fs.readFileSync(name),raw("OLD"));

  const receipt = JSON.parse(run(nativeEditor,[p.id,...write]));
  const {id,readback} = receipt;
  assert.match(id,/^R[A-Za-z0-9]{24}$/);
  assert.notEqual(id,p.id);
  assert.deepEqual(receipt,{
    schema_version:1,kind:"edit_receipt",verdict:"passed",baseline_id:p.id,id,
    scope:"tracked",checked_files:1,edits:1,counts:[1,1],index_entries:"passed",
    changed:[file],remaining:[{path:file,positions:[[1,3]]}],readback,
  });
  assert.deepEqual(readback,{id,complete:true,items:[{path:file,encoding:"utf-16le",
    text:text("NEW"),sha256:createHash("sha256").update(raw("NEW")).digest("hex")}]});
  checkPage(read(...page(id,"--lines")),id,readback.items[0].text,null);
  assert.deepEqual(fs.readFileSync(name),raw("NEW"));
  assert.deepEqual(index(),before);
}

function readWritten({cwd,run,sash}) {
  const a = "a.ini", b = "b 费用.ini", c = "c.ini";
  const file = name => path.join(cwd,name);
  const bytes = name => fs.readFileSync(file(name));
  const plain = word => word+"=42\n# OLD\r\n";
  const wide = word => "设置="+word+"\r\n🙂";
  const utf16 = text => Buffer.from("\ufeff"+text,"utf16le");
  const kept = "# OLD\nprotected-only\n";
  fs.writeFileSync(file(a),plain("OLD"));
  fs.writeFileSync(file(b),utf16(wide("OLD")));
  fs.writeFileSync(file(c),kept);
  run("git",["-c","core.autocrlf=false","add","--",a,b,c]);
  const index = bytes(".git/index");
  const review = terms => JSON.parse(run(sash,["find",...terms,"--review","--brief","--ascii-json"]));
  const write = ["--keep-line",a+":2","--keep-line",c+":1","--read-written","--write",b,a];
  function check(doc,id,word) {
    assert.equal(doc.verdict,"passed");
    assert.match(id,/^R[A-Za-z0-9]{24}$/);
    assert.deepEqual(bytes(a),Buffer.from(plain(word)));
    assert.deepEqual(bytes(b),utf16(wide(word)));
    assert.deepEqual(bytes(c),Buffer.from(kept));
    assert.deepEqual(bytes(".git/index"),index);
    const items = [[a,"utf-8",plain(word)],[b,"utf-16le",wide(word)]].map(([path,encoding,text]) =>
      ({path,encoding,text,sha256:createHash("sha256").update(bytes(path)).digest("hex")}));
    assert.deepEqual(doc.readback,{id,complete:true,items});
    const guarded = JSON.parse(run(sash,["read",a,b,"--if-unchanged",id,"--ascii-json"]));
    assert.deepEqual(guarded.items.map(({path,encoding,text,sha256}) => ({path,encoding,text,sha256})),items);
  }

  const first = review(["OLD","--also","NEW"]);
  const replace = n => [first.id,"--replace","OLD","NEW","tracked",n,...write];
  const refused = run(nativeEditor,replace("3"),1);
  assert.doesNotMatch(refused,/readback|protected-only|=42/);
  assert.deepEqual(JSON.parse(refused).written,[]);
  assert.deepEqual(bytes(a),Buffer.from(plain("OLD")));
  assert.deepEqual(bytes(b),utf16(wide("OLD")));
  const wire = run(nativeEditor,replace("2"));
  assert.doesNotMatch(wire,/[^\x00-\x7f]|protected-only/);
  const brief = JSON.parse(wire);
  assert.deepEqual(brief.changed,[a,b]);
  assert.deepEqual(brief.remaining,[{path:a,positions:[[2,3]]},{path:c,positions:[[1,3]]}]);
  check(brief,brief.id,"NEW");

  // Both original OLD rows stay protected. Only written paths can return text.
  const rules = ["--pair","NEW","FRESH","--pair","OLD","NEW","--scope","tracked"];
  const pairs = review(rules);
  const full = JSON.parse(run(nativeEditor,[pairs.id,...rules,"--expect","2","--receipt",...write]));
  assert.deepEqual(full.written,[a,b]);
  assert.equal(full.verification.readback,undefined);
  check(full,full.verification.id,"FRESH");

  // Small UTF-8 input expands beyond the combined ASCII report budget.
  // Drop all text, including the first file, without losing the receipt.
  const tail = "\r\n"+"文".repeat(2700);
  fs.writeFileSync(file(b),"FRESH"+tail);
  const last = review(["FRESH","--also","DONE"]);
  const limited = JSON.parse(run(nativeEditor,[last.id,"--old","FRESH","--new","DONE",
    "--scope","tracked","--expect","2","--receipt","--read-written","--write",a,b]));
  assert.equal(limited.verdict,"passed");
  assert.deepEqual(limited.verification.receipt,{changed:[a,b],remaining:[]});
  assert.deepEqual(limited.readback,{id:limited.verification.id,complete:false,reason:"output_limit"});
  assert.deepEqual(bytes(a),Buffer.from(plain("DONE")));
  assert.deepEqual(bytes(b),Buffer.from("DONE"+tail));
  assert.deepEqual(bytes(".git/index"),index);
}

// Same approved edit on fresh checkouts. Only the space for readback changes.
function singleReceiptBudget({cwd,run,sash},short) {
  const name = "keys.txt", file = path.join(cwd,name);
  const index = () => fs.readFileSync(path.join(cwd,".git/index"));
  const text = word => '"'+word+'"\n'+("x".repeat(155)+"\n").repeat(99);
  fs.writeFileSync(file,text("OLD"));
  run("git",["-c","core.autocrlf=false","add","--",name]);
  const before = index();
  const review = JSON.parse(run(sash,["find",'"OLD"',"--also",'"NEW"',"--review","--brief"]));
  assert.deepEqual(review.query,{query:'"OLD"',also:['"NEW"'],scope:"tracked"});
  assert.deepEqual(review.review.files[0].rows,[[1,[1],'"OLD"']]);
  assert.ok(review.complete && review.baseline.exact_ready && review.baseline.index_ready);
  const wire = run(nativeEditor,[review.id,"--old",'"OLD"',"--new",'"NEW"',"--scope","tracked",
    "--expect","1","--receipt",...(short ? ["--brief"] : []),"--read-written","--write",name]);
  const doc = JSON.parse(wire);
  assert.equal(doc.verdict,"passed");
  assert.equal(doc.baseline_id,review.id);
  assert.equal(fs.readFileSync(file,"utf8"),text("NEW"));
  assert.deepEqual(index(),before);
  if (short) {
    assert.ok(Buffer.byteLength(wire.trimEnd())<=16*1024);
    assert.equal(doc.kind,"edit_receipt");
    assert.equal(doc.index_entries,"passed");
    assert.deepEqual(doc.changed,[name]);
    assert.deepEqual(doc.remaining,[]);
    assert.deepEqual(doc.readback,{id:doc.id,complete:true,items:[{path:name,encoding:"utf-8",
      text:text("NEW"),sha256:createHash("sha256").update(text("NEW")).digest("hex")}]});
  } else {
    const v = doc.verification;
    assert.equal(v.index_entries.verdict,"passed");
    assert.deepEqual(v.receipt,{changed:[name],remaining:[]});
    assert.deepEqual(doc.readback,{id:v.id,complete:false,reason:"output_limit"});
    const read = JSON.parse(run(sash,["read",name,"--if-unchanged",v.id,"--ascii-json"]));
    assert.equal(read.items[0].text,text("NEW"));
  }
}

function numberedReceipt({cwd,run,sash}) {
  const names = ["a.ini","b.ini","c.ini"];
  const file = name => path.join(cwd,name);
  const bytes = () => [...names,".git/index"].map(name => fs.readFileSync(file(name)));
  const wide = text => Buffer.from("\ufeff"+text+"\r\n","utf16le");
  fs.writeFileSync(file(names[0]),"A B\r\n");
  fs.writeFileSync(file(names[1]),wide("A B"));
  fs.writeFileSync(file(names[2]),"staged");
  run("git",["-c","core.autocrlf=false","add","--",...names]);
  fs.writeFileSync(file(names[2]),"A B\n# A B\r\n");
  const before = bytes();
  const rules = ["--pair","A","B","--pair","B","C","--scope","tracked"];
  const review = () => {
    const doc = JSON.parse(run(sash,["find",...rules,"--review","--numbered","--ascii-json"]));
    assert.equal(doc.kind,"numbered_pair_review");
    assert.ok(doc.complete && doc.baseline.exact_ready && doc.baseline.index_ready && doc.baseline.keep_on_verify);
    assert.deepEqual(doc.issues,[]);
    assert.deepEqual(doc.review.files.map(f => [f.file,f.path,f.rows.map(r => r[2])]),[
      [1,"a.ini",["A B"]],[2,"b.ini",["A B"]],[3,"c.ini",["A B","# A B"]],
    ]);
    return doc.id;
  };
  // File 1 is fully protected. File 3 appears in both lists and is
  // approved before file 2. Neither selection defines the numbering.
  const approve = (id,n) => [id,...rules,"--expect",n,"--receipt","--numbered",
    "--keep-row","3:2","--keep-row","1:1","--write-files","3","2"];
  const failure = JSON.parse(run(nativeEditor,approve(review(),"3"),1));
  assert.equal(failure.reason,"count_mismatch");
  assert.equal(failure.verdict,"stopped");
  assert.deepEqual(failure.written,[]);
  assert.deepEqual(bytes(),before);
  const id = review();
  const doc = JSON.parse(run(nativeEditor,approve(id,"4")));
  assert.match(doc.id,/^R[A-Za-z0-9]{24}$/);
  assert.notEqual(doc.id,id);
  assert.deepEqual(doc,{
    schema_version:1,kind:"numbered_pair_receipt",verdict:"passed",baseline_id:id,id:doc.id,
    scope:"tracked",checked_files:3,edits:4,counts:[2,4,4,2],index_entries:"passed",
    changed:[2,3],remaining:[
      [1,0,[[1,1]]],[1,2,[[1,3]]],[2,2,[[1,1]]],
      [3,0,[[2,3]]],[3,2,[[1,1],[2,5]]],
    ],
  });
  assert.deepEqual(bytes(),[before[0],wide("B C"),Buffer.from("B C\n# A B\r\n"),before[3]]);
}

function numberedPairs({cwd,env,run,sash}) {
  const name = "app.ini";
  const file = path.join(cwd,name);
  const index = path.join(cwd,".git/index");
  const state = id => path.join(env.SASH_STATE_DIR,"results-v1",id+".json");
  fs.writeFileSync(file,"staged");
  run("git",["-c","core.autocrlf=false","add","--",name]);
  const originalIndex = fs.readFileSync(index);
  const rules = ["--pair","A","B","--pair","B","C","--scope","tracked"];
  const find = ["find",...rules,"--review","--ascii-json"];
  const original = Buffer.from("A B\r\n");
  fs.writeFileSync(file,original);
  const numbered = JSON.parse(run(sash,[...find,"--numbered"]));
  const plain = JSON.parse(run(sash,find));
  const single = JSON.parse(run(sash,["find","A","--also","B","--scope","tracked","--review","--numbered","--ascii-json"]));
  const pick = ["--write-files","1"];
  const edit = (id,selection=pick) => [id,...rules,"--expect","2","--receipt",...selection];
  function refuse(args) {
    const before = fs.readFileSync(file);
    const report = JSON.parse(run(nativeEditor,args,1));
    assert.equal(report.verdict,"stopped");
    assert.equal(report.phase,"plan");
    assert.deepEqual(report.written,[]);
    assert.deepEqual(fs.readFileSync(file),before);
    assert.deepEqual(fs.readFileSync(index),originalIndex);
  }
  refuse(edit(plain.id));
  refuse(edit(single.id));
  refuse([numbered.id,"--replace","A","B","tracked","1",...pick]);
  refuse(edit(numbered.id,["--write-files","1","1"]));
  refuse(edit(numbered.id,["--write-files","2"]));
  refuse(edit(numbered.id,["--keep-row","1:2",...pick]));
  const record = state(numbered.id);
  const bytes = fs.readFileSync(record);
  for (const damage of [
    s => {s.files[name].planned=0;},
    s => {s.auto_utf16=[name];},
    s => {s.hits[0].column=3;},
    s => {s.hits[0].pattern=2;},
  ]) {
    const saved = JSON.parse(bytes);
    damage(saved.value.numbered_pairs_v1);
    fs.writeFileSync(record,JSON.stringify(saved));
    refuse(edit(numbered.id));
  }
  fs.writeFileSync(record,bytes);
  fs.writeFileSync(file,"B A\r\n");
  refuse(edit(numbered.id));
  fs.writeFileSync(file,original);
  const done = JSON.parse(run(nativeEditor,edit(numbered.id)));
  assert.equal(done.verdict,"passed");
  assert.deepEqual(fs.readFileSync(file),Buffer.from("B C\r\n"));
  refuse(edit(done.verification.id));

  // Two byte spellings of the same GBK character cannot be recovered
  // from decoded lines. A damaged claim of reversibility must fail early.
  const gbk = ["--pair","X","Y","--pair","€","中","--scope","tracked"];
  fs.writeFileSync(file,Buffer.from([88,13,10,0xa2,0xe3,13,10,0x80]));
  const observed = JSON.parse(run(sash,["find",...gbk,"--encoding-path",name+"=gbk",
    "--review","--numbered","--ascii-json"]));
  const saved = JSON.parse(fs.readFileSync(state(observed.id)));
  saved.value.numbered_pairs_v1.files[name].gbk_old_roundtrips=true;
  fs.writeFileSync(state(observed.id),JSON.stringify(saved));
  refuse([observed.id,...gbk,"--expect","2","--receipt","--keep-row","1:2",...pick]);
}

// Both quick starts must use the same commands as the full writer reference.
function helpCommands({run,sash}) {
  const commands = [[sash,["--help"]],[sash,["find","--help"]],[nativeEditor,["--help"]]]
    .map(([exe,args]) => {
      const help = run(exe,args);
      assert.ok(help.includes("--encoding-path src/legacy=gbk"));
      assert.ok(help.includes("--encoding '**/*.ini=utf-8'"));
      assert.match(help,/require baseline\.keep_on_verify\. Before --write add\s+--keep-line src\/a\.ini:2\s/);
      assert.match(help,/COUNT excludes all\s+OLD matches on those lines/);
      assert.match(help,/trusted same-build EXEs/);
      assert.match(help,/baseline\.exact_ready and baseline\.index_ready/);
      assert.match(help,/matching baseline_id, verdict and index_entries\s+both passed/);
      assert.match(help,/--terms-stdin/);
      if (exe === sash) {
        const quick = help.slice(help.indexOf("Windows quick start"));
        assert.match(quick,/find OLD --locations --ascii-json/);
        assert.match(quick,/capture_complete.*has_more/);
        assert.match(quick,/Full hits are saved unless --no-store/);
        assert.ok(Buffer.byteLength(quick) <= 2048);
        assert.match(quick,/working in both commands/);
        assert.match(quick,/brief_review includes OLD lines/);
        assert.match(quick,/List only files to change/);
        assert.match(quick,/receipt checks exact bytes in scope and\s+staged entries repo-wide at review and verification/);
        assert.match(quick,/Recheck for later changes/);
        assert.match(quick,/sash-edit\.exe --help/);
      } else {
        assert.match(help,/Repeat --path for literal files or folders and --suffix/);
        assert.match(help,/Matching lines are already in the review\./);
        assert.match(help,/Folder filter, first line of each \.ini with OLD under src/);
        assert.match(help,/Files only, each --path must name a file in the search/);
        assert.match(help,/secrets and kept lines/);
        assert.match(help,/--scope working on find use working in the writer/);
        assert.ok(help.includes("--preview-keep-file src/old.ini"));
        assert.ok(help.includes("--keep-file src/old.ini"));
        assert.match(help,/verification\.index_entries\.verdict/);
        assert.match(help,/exact bytes across the selected scope and staged entries across the repository/);
        assert.match(help,/compares staged entries at review and verification/);
      }
      assert.match(help,/--preview-keep-prefix '# keep'/);
      assert.ok(help.includes("--preview-keep-new"));
      assert.ok(help.includes("baseline.index_recheck.verdict"));
      assert.match(help,/preview\.expect, preview\.write and preview\.keep_lines/);
      assert.match(help,/preview\.unavailable/);
      assert.match(help,/separate approval/);
      assert.match(help,/Never retry a write/);
      return help.split(/\r?\n/).map(s => s.trim()).filter(s => /^sash(?:-edit)?\.exe /.test(s));
    });
  const expected = [
    "sash.exe find OLD --also NEW --scope tracked --path src --path tests --suffix .ini --suffix .cfg --review --brief --ascii-json",
    "sash.exe find OLD --also NEW --path src --suffix .ini --scope working --review --brief --read-matches --lines 1 --ascii-json",
    "sash.exe find OLD --also NEW --path src/a.ini --path src/b.ini --review --brief --read-paths --ascii-json",
    "sash-edit.exe ID --replace OLD NEW tracked COUNT --write src/a.ini src/b.ini",
    "sash.exe find --pair A B --pair B C --path src/a.ini --path src/b.ini --review --brief --read-paths --changes --ascii-json",
    "sash-edit.exe ID --pair A B --pair B C --scope tracked --expect COUNT --receipt --write src/a.ini src/b.ini",
  ];
  for (const lines of commands.slice(0,2)) assert.deepEqual(lines,[expected[0],expected[3]]);
  assert.deepEqual(commands[2],expected);
  const [folders,headers,find,write,pairFind,pairWrite] = commands[2].map(line => line.split(" ").slice(1));
  return {folders,headers,find,write,pairFind,pairWrite};
}

function helpFolders({cwd,run,sash},{folders:args,headers}) {
  const a = "src/legacy/app.ini", b = "tests/app.cfg", c = "tests/local.ini";
  const local = "src/local.ini", other = "src/new.ini";
  const file = name => path.join(cwd,name);
  for (const dir of ["src/legacy","tests"]) fs.mkdirSync(file(dir),{recursive:true});
  const gbk = Buffer.from([0xc2,0xa9,0x3d,0x4f,0x4c,0x44]); // 漏=OLD
  fs.writeFileSync(file(a),gbk);
  fs.writeFileSync(file(b),"staged");
  fs.writeFileSync(file("src/other.txt"),"OLD");
  fs.writeFileSync(file("outside.ini"),"OLD");
  run("git",["-c","core.autocrlf=false","add","--",a,b,"src/other.txt","outside.ini"]);
  fs.writeFileSync(file(b),"OLD\r\n");
  fs.writeFileSync(file(c),"OLD");
  fs.writeFileSync(file(local),"edit=yes\r\nname=OLD\n");
  fs.writeFileSync(file(other),"name=NEW\n");
  const snapshot = () => [a,b,c,local,other,"src/other.txt","outside.ini",".git/index"].map(p => fs.readFileSync(file(p)));
  const before = snapshot();
  const check = (extra) => {
    const data = JSON.parse(run(sash,[...args,...extra]));
    assert.equal(data.kind,"brief_review");
    assert.ok(data.complete && data.baseline.exact_ready && data.baseline.index_ready);
    assert.deepEqual(data.issues,[]);
    assert.deepEqual(data.counts,[2,0]);
    assert.deepEqual(data.review.files.map(f => f.path),[a,b]);
    assert.deepEqual(data.review.files[1].rows,[[1,[1],"OLD"]]);
    assert.deepEqual(snapshot(),before);
    return data.review.files[0].rows;
  };
  // The same bytes are valid in both codecs. A suffix filter alone cannot select the codec.
  assert.deepEqual(check([]),[[1,[3],"©=OLD"]]);
  assert.deepEqual(check(["--encoding-path","src/legacy=gbk"]),[[1,[3],"漏=OLD"]]);
  assert.deepEqual(check(["--encoding","**/*.ini=utf-8"]),[[1,[3],"©=OLD"]]);

  // The review includes matching lines. Only OLD files supply first-line text.
  const checks = JSON.parse(run(sash,headers));
  const {proposal,read} = checks;
  assert.equal(checks.kind,"review_checks");
  assert.ok(checks.complete && proposal.complete && read.complete);
  assert.deepEqual(proposal.query,{query:"OLD",also:["NEW"],paths:["src"],globs:["*.ini"],scope:"working"});
  assert.equal(proposal.files_read,3);
  assert.deepEqual(proposal.counts,[2,1]);
  assert.deepEqual(proposal.review.files.map(f => [f.path,f.rows]),[
    [a,[[1,[3],"©=OLD"]]],[local,[[2,[6],"name=OLD"]]],
  ]);
  assert.equal(read.baseline_id,proposal.id);
  assert.deepEqual(read.items.map(i => [i.path,i.start,i.end,i.text,i.next_line,i.issue]),[
    [a,1,1,"©=OLD",null,null],[local,1,1,"edit=yes\r\n",2,null],
  ]);
  assert.deepEqual(snapshot(),before);

  // An index match during a stopped review neither clears the gap nor predicts later staging.
  fs.writeFileSync(file(c),"OLD\0\n");
  run("git",["-c","core.autocrlf=false","add","--",c]);
  const atStop = snapshot();
  const stopped = JSON.parse(run(sash,args,2));
  assert.equal(stopped.verdict,"unknown");
  assert.equal(stopped.complete,false);
  assert.equal(stopped.hit_capture_complete,true);
  assert.equal(stopped.issues_truncated,false);
  assert.equal(stopped.baseline.exact_ready,false);
  assert.deepEqual(stopped.baseline.index_recheck,{verdict:"passed",reason:null});
  assert.deepEqual(stopped.issues.map(i => [i.path,i.code]),[[c,"decoded_nul"]]);
  assert.deepEqual(stopped.hits.map(h => [h.path,h.line,h.column]),[[a,1,3],[b,1,1]]);
  assert.equal(stopped.preview,undefined);
  assert.deepEqual(snapshot(),atStop);
  fs.writeFileSync(file("outside.ini"),"different staged text");
  run("git",["-c","core.autocrlf=false","add","--","outside.ini"]);
  fs.writeFileSync(file("outside.ini"),"OLD");
  const afterStage = snapshot();
  const later = JSON.parse(run(sash,["verify",stopped.id,"--same-index","--ascii-json"],1));
  assert.equal(later.baseline_id,stopped.id);
  assert.equal(later.worktree_checked,false);
  assert.deepEqual(later.index_entries,{verdict:"failed",reason:"staged_entries_changed"});
  assert.deepEqual(snapshot(),afterStage);
}

function keepNewExample({cwd,run,sash}) {
  const a = "catalog.ini", b = "stable.ini";
  const file = name => path.join(cwd,name);
  const snapshot = () => [a,b,".git/index"].map(p => fs.readFileSync(file(p)));
  fs.writeFileSync(file(a),"staged copy");
  fs.writeFileSync(file(b),"name=log.id.v2\n");
  run("git",["-c","core.autocrlf=false","add","--",a,b]);
  const find = ["find","log.id","--also","log.id.v2","--scope","tracked","--suffix",".ini",
    "--review","--brief","--preview-keep-new","--preview-keep-prefix","# keep ","--ascii-json"];
  const write = ["--replace","log.id","log.id.v2","tracked","2",
    "--keep-line",a+":2","--keep-line",a+":3","--keep-line",b+":1","--write",a];
  // Compare both translations as text. Only the fixed argument lists above run.
  const {notes,blocks} = releaseExamples("0.32.0");
  const commands = [
    "C:\\Tools\\Sash\\sash.exe "+find.map(s => s==="# keep " ? "'# keep '" : s).join(" ")+"\n",
    "C:\\Tools\\Sash\\sash-edit.exe ID "+write.join(" ")+"\n",
  ];
  assert.deepEqual(blocks,[...commands,...commands]);
  const sections = notes.split("\n## 中文\n");
  assert.equal(sections.length,2);
  for (const section of sections) {
    for (const command of commands) assert.ok(section.includes(command));
  }

  const tail = "\r\nkey=log.id.v2\r\n# keep log.id log.id.v2\r\n";
  fs.writeFileSync(file(a),"key=log.id.v2 log.id"+tail);
  const mixed = snapshot();
  const rule = {keep_new:true,keep_prefix:"# keep "};
  const refused = JSON.parse(run(sash,find,2));
  assert.equal(refused.verdict,"unknown");
  assert.deepEqual(refused.preview,{rule,unavailable:"mixed_old_and_new_line"});
  assert.deepEqual(snapshot(),mixed);

  // Only the explicit prefix can protect a mixed line. Keep the other existing targets too.
  fs.writeFileSync(file(a),"key=log.id log.id"+tail);
  const before = snapshot();
  const review = JSON.parse(run(sash,find));
  assert.equal(review.kind,"brief_review");
  assert.match(review.id,/^R[A-Za-z0-9]{24}$/);
  assert.equal(review.boundary,"git_root");
  assert.equal(review.files_read,2);
  assert.deepEqual(review.query,{query:"log.id",also:["log.id.v2"],scope:"tracked",globs:["*.ini"]});
  assert.ok(review.complete && review.baseline.exact_ready && review.baseline.index_ready && review.baseline.keep_on_verify);
  assert.deepEqual(review.issues,[]);
  assert.deepEqual(review.counts,[6,3]);
  assert.deepEqual(review.review.files.map(f => [f.path,f.rows]),[
    [a,[[1,[5,12],"key=log.id log.id"],[2,[5],"key=log.id.v2"],[3,[8,15],"# keep log.id log.id.v2"]]],
    [b,[[1,[6],"name=log.id.v2"]]],
  ]);
  assert.deepEqual(review.preview,{rule,expect:2,write:[a],keep_lines:[a+":2",a+":3",b+":1"]});
  assert.deepEqual(snapshot(),before);

  // Supply the approvals independently. OLD occurs inside every resulting NEW.
  const receipt = JSON.parse(run(nativeEditor,[review.id,...write]));
  assert.match(receipt.id,/^R[A-Za-z0-9]{24}$/);
  assert.notEqual(receipt.id,review.id);
  assert.deepEqual(receipt,{
    schema_version:1,kind:"edit_receipt",verdict:"passed",baseline_id:review.id,id:receipt.id,
    scope:"tracked",checked_files:2,edits:2,counts:[6,5],index_entries:"passed",changed:[a],
    remaining:[{path:a,positions:[[1,5],[1,15],[2,5],[3,8],[3,15]]},{path:b,positions:[[1,6]]}],
  });
  const edited = [Buffer.from("key=log.id.v2 log.id.v2"+tail),before[1],before[2]];
  assert.deepEqual(snapshot(),edited);

  // A host that missed the final reply still has the review and approved exceptions.
  const verify = ["verify",review.id,"--receipt","--keep-line",a+":2",
    "--keep-line",a+":3","--keep-line",b+":1","--ascii-json"];
  const checked = JSON.parse(run(sash,verify));
  assert.equal(checked.baseline_id,review.id);
  assert.equal(checked.complete,true);
  assert.equal(checked.verdict,"passed");
  assert.equal(checked.replacement.verdict,"passed");
  assert.equal(checked.index_entries.verdict,"passed");
  assert.equal(checked.replacement.checked_files,receipt.checked_files);
  assert.equal(checked.replacement.verified_replacements,receipt.edits);
  assert.deepEqual(checked.counts,receipt.counts);
  assert.deepEqual(checked.receipt,{changed:receipt.changed,remaining:receipt.remaining});
  assert.deepEqual(snapshot(),edited);

  // A change outside the written file leaves every match and count intact.
  fs.appendFileSync(file(b),"unrelated\n");
  const drift = snapshot();
  const failed = JSON.parse(run(sash,verify,1));
  assert.equal(failed.verdict,"failed");
  assert.equal(failed.replacement.verdict,"failed");
  assert.deepEqual(failed.counts,receipt.counts);
  assert.ok(!("receipt" in failed));
  assert.deepEqual(snapshot(),drift);
}

// Match the release instructions against the checked arguments. The notes
// never select a program, supply arguments or run as shell input.
function checkReleaseReview(find,write,remaining) {
  const {notes,blocks} = releaseExamples("0.26.0");
  const bin = "C:\\Tools\\Sash\\";
  assert.deepEqual(blocks,[
    bin+"sash.exe "+find.join(" ")+"\n",
    bin+"sash-edit.exe ID "+write.slice(1).join(" ")+"\n",
    bin+"sash.exe "+find.filter(arg => arg !== "--read-paths").join(" ")+"\n",
    bin+"sash.exe read src/a.ini src/b.ini --if-unchanged ID --ascii-json\n",
  ]);
  assert.ok(notes.split("\n").includes(JSON.stringify(remaining)));
}

// The writer checks its own plan. No extra command is needed even with
// two exceptions on the same line. Test a later guarded read separately.
function helpExample({cwd,run,sash},help,{keepLine=false,briefOnly=false}={}) {
  const find = briefOnly ? help.folders : help.find;
  const write = help.write.slice();
  const a = "src/a.ini", b = "src/b.ini";
  const file = p => path.join(cwd,p);
  const wide = word => Buffer.from("\ufeffvalue="+word+"\r\n","utf16le");
  fs.mkdirSync(file("src"));
  if (briefOnly) fs.mkdirSync(file("tests"));
  fs.writeFileSync(file(a),"staged version");
  fs.writeFileSync(file(b),wide("OLD"));
  fs.writeFileSync(file("notes.txt"),"OLD");
  run("git",["-c","core.autocrlf=false","add","--",a,b,"notes.txt"]);
  const second = keepLine ? "# OLD OLD" : "other=1";
  fs.writeFileSync(file(a),"OLD=OLD\n"+second+"\r\n");

  if (briefOnly) {
    // An empty selected directory is a coverage gap, even when the index matches.
    const stopped = JSON.parse(run(sash,find,2));
    assert.equal(stopped.complete,false);
    assert.equal(stopped.baseline.exact_ready,false);
    assert.equal(stopped.baseline.index_recheck.verdict,"passed");
    assert.deepEqual(stopped.issues,[{path:"tests",reason:"no_candidates"}]);
    fs.writeFileSync(file("tests/quiet.cfg"),"stable\n");
    run("git",["-c","core.autocrlf=false","add","--","tests/quiet.cfg"]);
  }
  const index = fs.readFileSync(file(".git/index"));
  const checks = JSON.parse(run(sash,find));
  const review = briefOnly ? checks : checks.proposal;
  if (briefOnly) {
    assert.equal(review.cli_exit,0);
    assert.equal(review.files_read,3);
    assert.deepEqual(review.query,{query:"OLD",also:["NEW"],paths:["src","tests"],globs:["*.ini","*.cfg"],scope:"tracked"});
  } else {
    assert.equal(checks.kind,"review_checks");
    assert.equal(checks.complete,true);
    assert.equal(checks.changes,undefined);
    const {read} = checks;
    assert.deepEqual([checks,review,read].map(part => part.cli_exit),[0,0,0]);
    assert.equal(read.baseline_id,review.id);
    assert.deepEqual(read.items.map(i => [i.path,i.encoding,i.text,i.next_line,i.issue]),[
      [a,"utf-8","OLD=OLD\n"+second+"\r\n",null,null],
      [b,"utf-16le","value=OLD\r\n",null,null],
    ]);
    assert.deepEqual(review.query,{query:"OLD",also:["NEW"],paths:[a,b],scope:"tracked"});
  }
  assert.equal(review.kind,"brief_review");
  assert.equal(review.complete,true);
  assert.equal(review.boundary,"git_root");
  assert.deepEqual(review.issues,[]);
  assert.ok(review.baseline.exact_ready && review.baseline.index_ready);
  const rows = [[1,[1,5],"OLD=OLD"]];
  if (keepLine) rows.push([2,[3,7],second]);
  assert.deepEqual(review.counts,[keepLine ? 5 : 3,0]);
  assert.deepEqual(review.review.files,[
    {path:a,encoding:"utf-8",count:keepLine ? 4 : 2,rows},
    {path:b,encoding:"utf-16le",count:1,rows:[[1,[7],"value=OLD"]]},
  ]);
  assert.match(review.id,/^R[A-Za-z0-9]{24}$/);
  if (keepLine) {
    assert.equal(review.baseline.keep_on_verify,true);
    write.splice(write.indexOf("--write"),0,"--keep-line",a+":2");
  }
  assert.equal(fs.readFileSync(file(a),"utf8"),"OLD=OLD\n"+second+"\r\n");
  assert.deepEqual(fs.readFileSync(file(b)),wide("OLD"));
  assert.deepEqual(fs.readFileSync(file(".git/index")),index);

  // Only approve the reviewed fixture, after checking every target and row.
  write[0] = review.id;
  write[write.indexOf("COUNT")] = "3";
  const exceptions = keepLine ? ["--keep-line",a+":2"] : [];
  assert.deepEqual(write,[review.id,"--replace","OLD","NEW","tracked","3",...exceptions,"--write",a,b]);
  const remaining = keepLine ? [{path:a,positions:[[2,3],[2,7]]}] : [];
  if (keepLine && !briefOnly) checkReleaseReview(find,write,remaining);
  const receipt = JSON.parse(run(nativeEditor,write));
  assert.deepEqual(receipt,{
    schema_version:1,kind:"edit_receipt",verdict:"passed",baseline_id:review.id,id:receipt.id,
    scope:"tracked",checked_files:briefOnly ? 3 : 2,edits:3,counts:[keepLine ? 2 : 0,3],index_entries:"passed",
    changed:[a,b],remaining,
  });
  assert.match(receipt.id,/^R[A-Za-z0-9]{24}$/);
  assert.notEqual(receipt.id,review.id);
  assert.equal(fs.readFileSync(file(a),"utf8"),"NEW=NEW\n"+second+"\r\n");
  assert.deepEqual(fs.readFileSync(file(b)),wide("NEW"));
  assert.equal(fs.readFileSync(file("notes.txt"),"utf8"),"OLD");
  assert.deepEqual(fs.readFileSync(file(".git/index")),index);
  if (briefOnly) {
    const verify = ["verify",review.id,"--receipt",...exceptions,"--ascii-json"];
    const commands = [
      "C:\\Tools\\Sash\\sash.exe "+find.join(" ")+"\n",
      "C:\\Tools\\Sash\\sash-edit.exe ID "+write.slice(1).join(" ")+"\n",
      "C:\\Tools\\Sash\\sash.exe verify ID "+verify.slice(2).join(" ")+"\n",
    ];
    const {blocks,notes} = releaseExamples("0.38.1");
    assert.deepEqual(blocks,[...commands,...commands]);
    const sections = notes.split("\n## 中文\n");
    assert.equal(sections.length,2);
    for (const section of sections) {
      for (const command of commands) assert.ok(section.includes(command));
    }
    const fresh = JSON.parse(run(sash,verify));
    assert.equal(fresh.verdict,"passed");
    assert.equal(fresh.index_entries.verdict,"passed");
    assert.deepEqual(fresh.counts,receipt.counts);
    // A later change in a file with no OLD or NEW hits leaves all counts intact.
    const quiet = file("tests/quiet.cfg");
    assert.equal(fs.readFileSync(quiet,"utf8"),"stable\n");
    fs.appendFileSync(quiet,"later\n");
    const later = JSON.parse(run(sash,verify,1));
    assert.equal(later.verdict,"failed");
    assert.equal(later.replacement.verdict,"failed");
    assert.equal(later.index_entries.verdict,"passed");
    assert.deepEqual(later.counts,receipt.counts);
    assert.ok(!("receipt" in later));
    assert.equal(fs.readFileSync(quiet,"utf8"),"stable\nlater\n");
    assert.deepEqual(fs.readFileSync(file(".git/index")),index);
  } else if (keepLine) {
    const reread = JSON.parse(run(sash,["read",a,b,"--if-unchanged",receipt.id,"--ascii-json"]));
    assert.equal(reread.baseline_id,receipt.id);
    assert.deepEqual(reread.items.map(i => i.text),["NEW=NEW\n"+second+"\r\n","value=NEW\r\n"]);
    assert.deepEqual(fs.readFileSync(file(".git/index")),index);
  }
}

function suffixHelpExample({cwd,run,sash}) {
  const a = "app.ini", b = "etc/费用.ini", c = "keep.ini";
  const file = name => path.join(cwd,name);
  const read = name => fs.readFileSync(file(name));
  const wide = text => Buffer.from("\ufeff"+text+"\r\n","utf16le");
  fs.mkdirSync(file("etc"));
  fs.writeFileSync(file(a),"staged");
  fs.writeFileSync(file(c),"# keep OLD OLD\n");
  fs.writeFileSync(file(".gitignore"),"skip.ini\n");
  run("git",["-c","core.autocrlf=false","add","--",a,c,".gitignore"]);
  fs.writeFileSync(file(a),"OLD\n# keep OLD\r\n");
  fs.writeFileSync(file(b),wide("成本=OLD"));
  fs.writeFileSync(file("skip.ini"),"OLD");
  fs.writeFileSync(file("notes.txt"),"OLD");
  const untouched = () => [c,"skip.ini","notes.txt",".gitignore",".git/index"].map(read);
  const before = [read(a),read(b),...untouched()];
  const find = ["find","OLD","--also","NEW","--suffix",".ini","--scope","working",
    "--review","--brief","--ascii-json","--preview-keep-prefix"];
  const refused = JSON.parse(run(sash,[...find,"# absent","--read-matches"],2));
  assert.equal(refused.preview.unavailable,"prefix_not_found");
  assert.equal(refused.read,undefined);
  const combined = JSON.parse(run(sash,[...find,"# keep","--read-matches"]));
  assert.equal(combined.kind,"review_checks");
  assert.equal(combined.complete,true);
  const review = combined.proposal;
  assert.equal(combined.read.baseline_id,review.id);
  assert.deepEqual(combined.read.items.map(i => [i.path,i.text,i.next_line]),[
    [a,"OLD\n# keep OLD\r\n",null],[b,"成本=OLD\r\n",null],[c,"# keep OLD OLD\n",null],
  ]);
  assert.equal(review.kind,"brief_review");
  assert.equal(review.complete,true);
  assert.deepEqual(review.issues,[]);
  assert.equal(review.query.scope,"working");
  assert.deepEqual(review.counts,[5,0]);
  assert.ok(review.baseline.exact_ready && review.baseline.index_ready && review.baseline.keep_on_verify);
  assert.deepEqual(review.review.files.map(f => [f.path,f.rows]),[
    [a,[[1,[1],"OLD"],[2,[8],"# keep OLD"]]],
    [b,[[1,[4],"成本=OLD"]]],
    [c,[[1,[8,12],"# keep OLD OLD"]]],
  ]);
  assert.deepEqual(review.preview,{
    rule:{keep_prefix:"# keep"},expect:2,write:[a,b],keep_lines:[a+":2",c+":1"],
  });
  assert.deepEqual([read(a),read(b),...untouched()],before);
  // The preview never grants permission. Approve only the fixed fixture above.
  assert.match(review.id,/^R[A-Za-z0-9]{24}$/);
  const receipt = JSON.parse(run(nativeEditor,[review.id,"--replace","OLD","NEW","working","2",
    "--keep-line",a+":2","--keep-line",c+":1","--write",a,b]));
  assert.deepEqual(receipt,{
    schema_version:1,kind:"edit_receipt",verdict:"passed",baseline_id:review.id,id:receipt.id,
    scope:"working",checked_files:3,edits:2,counts:[3,2],index_entries:"passed",changed:[a,b],
    remaining:[{path:a,positions:[[2,8]]},{path:c,positions:[[1,8],[1,12]]}],
  });
  assert.deepEqual([read(a),read(b),...untouched()],
    [Buffer.from("NEW\n# keep OLD\r\n"),wide("成本=NEW"),...before.slice(2)]);
}

function pairedHelpExample({cwd,run,sash},find,write) {
  const a = "src/a.ini", b = "src/b.ini";
  const file = p => path.join(cwd,p);
  const wide = text => Buffer.from("\ufeffvalue="+text+"\r\n","utf16le");
  const snapshot = () => [a,b,"notes.txt",".git/index"].map(p => fs.readFileSync(file(p)));
  fs.mkdirSync(file("src"));
  fs.writeFileSync(file(a),"staged version");
  fs.writeFileSync(file(b),wide("A B"));
  fs.writeFileSync(file("notes.txt"),"A B");
  run("git",["-c","core.autocrlf=false","add","--",a,b,"notes.txt"]);
  fs.writeFileSync(file(a),"A=1\nB=2\r\n");
  const before = snapshot();

  function inspect() {
    const checks = JSON.parse(run(sash,find));
    assert.equal(checks.kind,"review_checks");
    assert.equal(checks.complete,true);
    const {proposal:review,read,changes} = checks;
    assert.deepEqual([checks,review,read,changes].map(part => part.cli_exit),[0,0,0,0]);
    assert.equal(read.baseline_id,review.id);
    assert.deepEqual(read.items.map(i => [i.path,i.encoding,i.text,i.next_line,i.issue]),[
      [a,"utf-8","A=1\nB=2\r\n",null,null],
      [b,"utf-16le","value=A B\r\n",null,null],
    ]);
    assert.equal(changes.complete,true);
    assert.equal(changes.changes_truncated,false);
    assert.deepEqual(changes.changes.map(i => [i.path,i.xy]).sort(),[
      ["notes.txt","A."],[a,"AM"],[b,"A."],
    ]);
    assert.equal(review.kind,"brief_pair_review");
    assert.equal(review.verdict,"observed");
    assert.equal(review.complete,true);
    assert.equal(review.boundary,"git_root");
    assert.deepEqual(review.issues,[]);
    assert.deepEqual(review.query,{query:"A",also:["B","B","C"],scope:"tracked",paths:[a,b],
      simultaneous:true,source_hits_only:true});
    assert.ok(review.baseline.exact_ready && review.baseline.index_ready);
    assert.equal(review.baseline.planned_replacements,4);
    assert.deepEqual(review.counts,[2,2,2,0]);
    assert.deepEqual(review.review.files,[
      {path:a,encoding:"utf-8",count:2,rows:[[1,[[0,1]],"A=1"],[2,[[2,1]],"B=2"]]},
      {path:b,encoding:"utf-16le",count:2,rows:[[1,[[0,7],[2,9]],"value=A B"]]},
    ]);
    assert.match(review.id,/^R[A-Za-z0-9]{24}$/);
    assert.deepEqual(snapshot(),before);
    return review.id;
  }
  const approve = (id,count) => write.map(arg => arg==="ID" ? id : arg==="COUNT" ? count : arg);
  const refused = JSON.parse(run(nativeEditor,approve(inspect(),"3"),1));
  assert.equal(refused.verdict,"stopped");
  assert.equal(refused.phase,"plan");
  assert.equal(refused.reason,"count_mismatch");
  assert.equal(refused.partial_path,null);
  assert.deepEqual(refused.written,[]);
  assert.deepEqual(snapshot(),before);

  // The two new Bs must remain visible after the original Bs have become Cs.
  const id = inspect();
  const result = JSON.parse(run(nativeEditor,approve(id,"4")));
  assert.equal(result.verdict,"passed");
  assert.deepEqual(result.written,[a,b]);
  const v = result.verification;
  assert.equal(v.baseline_id,id);
  assert.equal(v.index_entries.verdict,"passed");
  assert.equal(v.replacement.checked_files,2);
  assert.equal(v.replacement.verified_replacements,4);
  assert.deepEqual(v.receipt,{changed:[a,b],remaining:[
    {path:a,pattern:2,positions:[[1,1]]},
    {path:b,pattern:2,positions:[[1,7]]},
  ]});
  assert.deepEqual(snapshot(),[Buffer.from("B=1\nC=2\r\n"),wide("B C"),...before.slice(2)]);
  // Only when fresh text is needed. The recheck ID now describes the written bytes.
  const reread = JSON.parse(run(sash,["read",a,b,"--if-unchanged",v.id,"--ascii-json"]));
  assert.notEqual(v.id,id);
  assert.equal(reread.baseline_id,v.id);
  assert.deepEqual(reread.items.map(i => i.text),["B=1\nC=2\r\n","value=B C\r\n"]);
  assert.deepEqual(snapshot(),[Buffer.from("B=1\nC=2\r\n"),wide("B C"),...before.slice(2)]);
}

// Pin the release example to a private fixture. Never execute text from
// documentation or use its paths to select an executable.
function releaseChain({cwd,run,sash}) {
  const rules = ["--pair","A","B","--pair","B","C","--scope","tracked"];
  const find = ["find",...rules,"--path","config","--review","--numbered","--ascii-json"];
  const write = [...rules,"--expect","2","--keep-row","1:2","--receipt","--write-files","1"];
  const notes = fs.readFileSync(path.join(__dirname,"../docs/releases/v0.23.0.md"),"utf8");
  assert.deepEqual(notes.split(/\r?\n/).filter(line => line.startsWith("C:\\Tools\\Sash\\")),[
    "C:\\Tools\\Sash\\sash.exe "+find.join(" "),
    "C:\\Tools\\Sash\\sash-edit.exe ID "+write.join(" "),
  ]);

  const a = "config/app.ini";
  const file = p => path.join(cwd,p);
  fs.mkdirSync(file("config"));
  fs.writeFileSync(file(a),"staged");
  // Large enough for grouped reads. Include a UTF-16 file and originals
  // that should never appear in the write list.
  const rest = new Map(Array.from({length:256},(_,i) => [
    "config/setting-"+i+".ini",
    i === 127 ? Buffer.from("\ufeffvalue=7\r\n","utf16le") : Buffer.from("value="+i+"\r\n"),
  ]));
  for (const [name,bytes] of rest) fs.writeFileSync(file(name),bytes);
  run("git",["-c","core.autocrlf=false","add","--","config"]);
  const index = fs.readFileSync(file(".git/index"));
  fs.writeFileSync(file(a),"A B\nA B\r\n");
  const review = JSON.parse(run(sash,find));
  assert.equal(review.kind,"numbered_pair_review");
  assert.equal(review.complete,true);
  assert.equal(review.boundary,"git_root");
  assert.equal(review.files_read,257);
  assert.deepEqual(review.issues,[]);
  assert.deepEqual(review.counts,[2,2,2,0]);
  assert.ok(review.baseline.exact_ready && review.baseline.index_ready && review.baseline.keep_on_verify);
  assert.deepEqual(review.review.files,[{file:1,path:a,encoding:"utf-8",count:4,
    rows:[[1,[[0,1],[2,3]],"A B"],[2,[[0,1],[2,3]],"A B"]]}]);
  assert.match(review.id,/^R[A-Za-z0-9]{24}$/);
  assert.equal(fs.readFileSync(file(a),"utf8"),"A B\nA B\r\n");

  const report = JSON.parse(run(nativeEditor,[review.id,...write]));
  assert.equal(report.verdict,"passed");
  assert.deepEqual(report.written,[a]);
  const v = report.verification;
  assert.equal(v.baseline_id,review.id);
  assert.equal(v.replacement.verified_replacements,2);
  assert.equal(v.replacement.checked_files,257);
  assert.equal(v.index_entries.verdict,"passed");
  assert.deepEqual(v.receipt,{changed:[a],remaining:[
    {path:a,pattern:0,positions:[[2,1]]},
    {path:a,pattern:2,positions:[[1,1],[2,3]]},
  ]});
  assert.equal(fs.readFileSync(file(a),"utf8"),"B C\nA B\r\n");
  for (const [name,bytes] of rest) assert.deepEqual(fs.readFileSync(file(name)),bytes);
  assert.deepEqual(fs.readFileSync(file(".git/index")),index);
}

function releaseTable({cwd,run,sash}) {
  const rules = ["--pair","A","B","--pair","B","C","--scope","tracked"];
  const find = ["find",...rules,"--path","config","--review","--numbered","--file-table","--ascii-json"];
  const write = [...rules,"--expect","2","--keep-row","2:1","--receipt","--numbered","--write-files","1"];
  const notes = fs.readFileSync(path.join(__dirname,"../docs/releases/v0.24.0.md"),"utf8");
  assert.deepEqual(notes.split(/\r?\n/).filter(line => line.startsWith("C:\\Tools\\Sash\\")),[
    "C:\\Tools\\Sash\\sash.exe "+find.join(" "),
    "C:\\Tools\\Sash\\sash-edit.exe ID "+write.join(" "),
  ]);
  const app = path.join(cwd,"config/app.ini");
  const legacy = path.join(cwd,"config/legacy.ini");
  const kept = Buffer.from("\ufeff# B\r\n","utf16le");
  fs.mkdirSync(path.dirname(app));
  fs.writeFileSync(app,"staged\n");
  fs.writeFileSync(legacy,kept);
  run("git",["-c","core.autocrlf=false","add","--","config"]);
  const index = path.join(cwd,".git/index");
  const staged = fs.readFileSync(index);
  fs.writeFileSync(app,"A B\n");
  const d = JSON.parse(run(sash,find));
  assert.equal(d.kind,"numbered_pair_table");
  assert.match(d.id,/^R[A-Za-z0-9]{24}$/);
  assert.equal(d.boundary,"git_root");
  assert.equal(d.verdict,"observed");
  assert.ok(d.complete && d.baseline.exact_ready && d.baseline.index_ready && d.baseline.keep_on_verify);
  assert.deepEqual(d.issues,[]);
  assert.deepEqual(d.query,{query:"A",also:["B","B","C"],scope:"tracked",paths:["config"],
    simultaneous:true,source_hits_only:true});
  assert.deepEqual(d.counts,[1,2,2,0]);
  assert.deepEqual(d.review,{path_prefix:"config/",columns:["file","suffix","encoding","count","rows"],
    files:[[1,"app.ini","utf-8",2,[[1,[[0,1],[2,3]],"A B"]]],
           [2,"legacy.ini","utf-16le",1,[[1,[[2,3]],"# B"]]]]});
  assert.equal(fs.readFileSync(app,"utf8"),"A B\n");
  assert.deepEqual(fs.readFileSync(legacy),kept);
  assert.deepEqual(fs.readFileSync(index),staged);

  const receipt = JSON.parse(run(nativeEditor,[d.id,...write]));
  assert.match(receipt.id,/^R[A-Za-z0-9]{24}$/);
  assert.notEqual(receipt.id,d.id);
  assert.deepEqual(receipt,{
    schema_version:1,kind:"numbered_pair_receipt",verdict:"passed",baseline_id:d.id,id:receipt.id,
    scope:"tracked",checked_files:2,edits:2,counts:[0,2,2,1],index_entries:"passed",changed:[1],
    remaining:[[1,2,[[1,1]]],[2,2,[[1,3]]]],
  });
  assert.ok(notes.split(/\r?\n/).includes(JSON.stringify(receipt.remaining)));
  assert.equal(fs.readFileSync(app,"utf8"),"B C\n");
  assert.deepEqual(fs.readFileSync(legacy),kept);
  assert.deepEqual(fs.readFileSync(index),staged);
}

async function check() {
  withCheckout(releaseTable);
  console.log("PASS release file table distinguishes new and protected positions across encodings");
  withCheckout(releaseChain);
  console.log("PASS release chain with 257 tracked files and mixed line endings");
  const help = withCheckout(helpCommands);
  withCheckout(ctx => helpFolders(ctx,help));
  console.log("PASS Windows help filters folders and suffixes and reads first lines of matching files");
  withCheckout(ctx => helpExample(ctx,help));
  console.log("PASS Windows help review and writer receipt with unstaged edits");
  withCheckout(ctx => helpExample(ctx,help,{keepLine:true}));
  console.log("PASS Windows help preserves both matches on one line and staged entries");
  withCheckout(ctx => helpExample(ctx,help,{keepLine:true,briefOnly:true}));
  console.log("PASS Windows quick start verifies kept positions and detects later drift in an unmatched file");
  withCheckout(suffixHelpExample);
  withCheckout(keepNewExample);
  console.log("PASS 0.32 bilingual release keeps existing names and refuses unprotected mixed lines");
  console.log("PASS Windows help suffix review, unavailable preview and kept-only file");
  console.log("PASS 0.26 release review, approved edit and two protected positions");
  withCheckout(releaseReadback);
  console.log("PASS 0.27 release review through line 101 and verified UTF-16LE readback");
  withCheckout(releaseBytePages);
  console.log("PASS 0.28 release review within 16 KiB, UTF-16LE continuation and changed-file refusal");
  withCheckout(releaseMatchHeaders);
  console.log("PASS 0.29 bilingual release identifies the editable UTF-16LE file by its first line");
  withCheckout(ctx => pairedHelpExample(ctx,help.pairFind,help.pairWrite));
  console.log("PASS Windows help paired review, count refusal and verified remaining positions");
  withCheckout(numberedPairs);
  console.log("PASS numbered pair IDs reject changed rows, damaged records and incompatible approvals");
  withCheckout(numberedReceipt);
  console.log("PASS numbered receipt keeps protected files and reversed approvals in review order");
  withCheckout(pairedReview);
  console.log("PASS paired UTF-16 review, single-pair writer refusal and external edit receipt");
  withCheckout(pairedWriter);
  console.log("PASS native paired swap with protected rows, mixed encodings and approval drift");
  withCheckout(readWritten);
  console.log("PASS verified written text, protected files, refusal and ASCII report limit");
  for (const short of [false,true]) withCheckout(ctx => singleReceiptBudget(ctx,short));
  console.log("PASS complete quoted readback fits the short receipt under the same 16 KiB limit");
  for (const staged of [false,true]) withCheckout(ctx => selectiveReceipt(ctx,staged));
  console.log("PASS bilingual selective receipt reports shifted hits and refuses unrelated staged changes");
  for (const lang of ["en","zh"]) {
    withCheckout(ctx => writerExceptions(ctx,lang));
    withCheckout(ctx => renameGuide(ctx,lang));
    withCheckout(ctx => guidePages(ctx,lang));
    withCheckout(({cwd,run,sash}) => {
      const a = "config/a.cfg", b = "config/legacy/b.cfg";
      const p = name => path.join(cwd,name);
      const read = name => fs.readFileSync(p(name));
      fs.mkdirSync(p("config/legacy"),{recursive:true});
      fs.writeFileSync(p(a),"already staged");
      run("git",["-c","core.autocrlf=false","add","--",a]);
      const index = read(".git/index");
      fs.writeFileSync(p(a),"OLD\r\n# OLD\r\n");
      const gbk = word => Buffer.concat([Buffer.from([0xc2,0xa9]),Buffer.from("="+word+"\r\n")]);
      fs.writeFileSync(p(b),gbk("OLD"));
      const guide = run(sash,["guide","--agent","writer","--lang",lang]);
      const result = JSON.parse(run(sash,sample(guide,"sash.exe find")));
      assert.equal(result.kind,"brief_review");
      assert.equal(result.verdict,"observed");
      assert.deepEqual(result.issues,[]);
      assert.deepEqual(result.query.encoding_paths,["config/legacy=gbk"]);
      assert.equal(result.complete,true);
      assert.equal(result.boundary,"git_root");
      assert.deepEqual(result.counts,[3,0]);
      assert.ok(result.baseline.exact_ready && result.baseline.index_ready && result.baseline.keep_on_verify);
      assert.deepEqual(result.review.files,[
        {path:a,encoding:"utf-8",count:2,rows:[[1,[1],"OLD"],[2,[3],"# OLD"]]},
        {path:b,encoding:"gbk",count:1,rows:[[1,[3],"漏=OLD"]]},
      ]);
      const args = sample(guide,"sash-edit.exe");
      assert.deepEqual(args,["ID","--replace","OLD","NEW","working","2","--keep-line",a+":2","--write",a,b]);
      assert.match(result.id,/^R[A-Za-z0-9]{24}$/);
      args[0] = result.id;
      const receipt = JSON.parse(run(nativeEditor,args));
      assert.match(receipt.id,/^R[A-Za-z0-9]{24}$/);
      assert.notEqual(receipt.id,result.id);
      assert.deepEqual(receipt,{
        schema_version:1,kind:"edit_receipt",verdict:"passed",baseline_id:result.id,id:receipt.id,
        scope:"working",checked_files:2,edits:2,counts:[1,2],index_entries:"passed",
        changed:[a,b],remaining:[{path:a,positions:[[2,3]]}],
      });
      assert.equal(read(a).toString(),"NEW\r\n# OLD\r\n");
      assert.deepEqual(read(b),gbk("NEW"));
      assert.deepEqual(read(".git/index"),index);
    });
  }
  console.log("PASS bilingual rename guide checks kept-only files, exact prefixes and staged entries");
  console.log("PASS bilingual writer guide requires UTF-8 and counts only replacements across kept lines");
  console.log("PASS bilingual writer guide pages and refusal after first-page drift");
  console.log("PASS bilingual writer guide and short verified receipt");

  await withCheckout(async ({cwd,env,sash,run}) => {
    const file = "费用.ini";
    const name = path.join(cwd,file);
    fs.writeFileSync(name,"OLD");
    run("git",["-c","core.autocrlf=false","add","--",file]);
    const index = fs.readFileSync(path.join(cwd,".git/index"));
    const form = {old:"OLD",new:"OLD2",scope:"tracked",paths:[file]};
    const host = {cwd,env,sash,nativeEditor,matchPolicy:"replaceOnce"};
    const declined = await start({...host,approve:()=>false},form);
    const choice = id => ({id,expect:1,write:[1],keep:[]});
    await assert.rejects(declined.request(choice(JSON.parse(declined.text).id)),/not approved/);
    assert.equal(fs.readFileSync(name,"utf8"),"OLD");
    const remaining = [{path:file,line:1,column:1}];
    let approvals = 0;
    const receipt = await start.propose({...host,chooseAndApprove(text) {
      approvals++;
      const {review,invocation} = JSON.parse(text);
      assert.deepEqual(review.files,[{file:1,path:file,encoding:"utf-8",hits:[[1,1,"OLD"]]}]);
      assert.equal(invocation.program,nativeEditor);
      assert.deepEqual(invocation.search,form);
      assert.equal(invocation.matchPolicy,"replaceOnce");
      assert.deepEqual(invocation.expectedRemaining,remaining);
      assert.deepEqual(invocation.argv,[review.id,"--old","OLD","--new","OLD2","--scope","tracked",
        "--expect","1","--receipt","--write",file]);
      return choice(review.id);
    }},form,{all:true});
    assert.equal(approvals,1);
    assert.deepEqual(receipt.remaining,remaining);
    assert.deepEqual(receipt.changed,[file]);
    assert.equal(receipt.indexSame,true);
    assert.equal(fs.readFileSync(name,"utf8"),"OLD2");
    assert.deepEqual(fs.readFileSync(path.join(cwd,".git/index")),index);
  });
  console.log("PASS trusted session refusal and approved single pass with the Windows writer");
  await withCheckout(largeBatch);
  console.log("PASS 64 numbered paired edits with 128 protected lines and complete positions");
  console.log("PASS oversized Windows approval stopped before callbacks and 64 numbered edits verified");
}

check().catch(error => {console.error(error); process.exitCode=1;});
