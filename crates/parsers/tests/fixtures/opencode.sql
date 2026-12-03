-- The persisted v1 shape: role, text, model and synthetic live in data JSON.
CREATE TABLE session(id TEXT PRIMARY KEY, directory TEXT NOT NULL, time_created INTEGER NOT NULL, parent_id TEXT);
CREATE TABLE message(id TEXT PRIMARY KEY, session_id TEXT NOT NULL REFERENCES session(id), time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL, data TEXT NOT NULL);
CREATE TABLE part(id TEXT PRIMARY KEY, message_id TEXT NOT NULL REFERENCES message(id), session_id TEXT NOT NULL, time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL, data TEXT NOT NULL);
CREATE INDEX message_session_time_created_id_idx ON message(session_id,time_created,id);
CREATE INDEX part_message_id_id_idx ON part(message_id,id);
INSERT INTO session VALUES ('s','/fixture/repo',1,NULL),('other','/fixture/repo',2,NULL),('child','/fixture/repo',3,'s');
INSERT INTO message VALUES
 ('m','s',1767441600000,1767441600000,'{"role":"user","time":{"created":1767441600000},"model":{"providerID":"example","modelID":"selected"}}'),
 ('n','s',1767441601000,1767441601000,'{"role":"user","time":{"created":1767441601000}}'),
 ('a','s',1767441602000,1767441602000,'{"role":"assistant","providerID":"example","modelID":"used","error":{"name":"MessageAbortedError"},"tokens":{"input":8,"output":3,"cache":{"read":7,"write":2}}}'),
 ('a2','s',1767441603000,1767441603000,'{"role":"assistant","error":{"name":"MessageAbortedError"},"tokens":{"input":0,"output":0,"cache":{"read":0,"write":0}}}'),
 ('a3','s',1767441604000,1767441604000,'{"role":"assistant","tokens":{"input":0,"output":0,"cache":{"read":0,"write":0}}}'),
 ('o','other',1767441603000,1767441603000,'{"role":"user"}'),
 ('c','child',1767441604000,1767441604000,'{"role":"user"}');
INSERT INTO part VALUES
 ('part_z','m','s',10,10,'{"type":"text","text":"hello"}'),
 ('part_a','m','s',11,11,'{"type":"text","text":"world"}'),
 ('part_b','m','s',12,12,'{"type":"text","text":"ignore me","synthetic":true}'),
 ('part_c','n','s',13,13,'{"type":"text","text":"synthetic only","synthetic":true}'),
 ('part_d','a','s',14,14,'{"type":"step-start"}'),
 ('part_e','a','s',15,15,'{"type":"text","text":"Assistant reply"}'),
 ('part_f','a','s',16,16,'{"type":"tool","callID":"oc_call","tool":"bash","state":{"status":"completed","input":{"command":"cargo test"},"output":"tool stdout"}}'),
 ('part_g','a','s',17,17,'{"type":"compaction"}'),
 ('part_zero','a3','s',18,18,'{"type":"step-finish","reason":"stop","tokens":{"input":0,"output":1,"cache":{"read":0,"write":0}}}'),
 ('part_h','o','other',18,18,'{"type":"text","text":"other session"}'),
 ('part_i','c','child',19,19,'{"type":"text","text":"child session"}');
