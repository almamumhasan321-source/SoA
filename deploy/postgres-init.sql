-- Six roles, six databases, and no service able to read another's tables.
-- Separation that depends on developers not writing the query is not
-- separation, so it is Postgres that refuses rather than a convention.
create role order_svc        login password 'order_pw';
create role inventory_svc    login password 'inventory_pw';
create role payment_svc      login password 'payment_pw';
create role loyalty_svc      login password 'loyalty_pw';
create role notification_svc login password 'notification_pw';
create role feed_svc         login password 'feed_pw';

create database order_db        owner order_svc;
create database inventory_db    owner inventory_svc;
create database payment_db      owner payment_svc;
create database loyalty_db      owner loyalty_svc;
create database notification_db owner notification_svc;
create database feed_db         owner feed_svc;

revoke connect on database order_db        from public;
revoke connect on database inventory_db    from public;
revoke connect on database payment_db      from public;
revoke connect on database loyalty_db      from public;
revoke connect on database notification_db from public;
revoke connect on database feed_db         from public;
